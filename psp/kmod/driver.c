/*
 * The USB function: one vendor interface with a bulk IN endpoint (0x81, PSP -> PC) and a bulk
 * OUT endpoint (0x02, PC -> PSP), under PSP-Controller's own product ID.
 *
 * The device answers Microsoft's OS descriptor questions (the "MSFT100" string, then the
 * compatible ID "WINUSB"), so Windows gives it its built-in WinUSB driver by itself the first
 * time it sees it. The PSP's bus driver answers every string request with the driver's one
 * string descriptor, so that descriptor is the "MSFT100" string, and the device names no
 * product or serial number.
 *
 * Rules: a request structure is never reused before its completion callback has run, and
 * nothing here waits without a timeout.
 */
#include <pspkernel.h>
#include <pspsdk.h>
#include <pspusb.h>
#include <pspusbbus.h>
#include <string.h>

#include "internal.h"

/* ---- descriptors ------------------------------------------------------------------------- */

static const struct DeviceDescriptor dev_desc = {
    .bLength = 18, .bDescriptorType = 0x01, .bcdUSB = 0x0200,
    .bDeviceClass = 0, .bDeviceSubClass = 0, .bDeviceProtocol = 0, .bMaxPacketSize = 64,
    .idVendor = 0, .idProduct = 0,      /* the bus driver fills these in                      */
    .bcdDevice = PCTL_USB_BCD,
    .iManufacturer = 0, .iProduct = 0, .iSerialNumber = 0, .bNumConfigurations = 1
};

static const struct ConfigDescriptor conf_desc = {
    .bLength = 9, .bDescriptorType = 0x02, .wTotalLength = 9 + 9 + 2 * 7,
    .bNumInterfaces = 1, .bConfigurationValue = 1, .iConfiguration = 0,
    .bmAttributes = 0xC0, .bMaxPower = 0
};

static const struct InterfaceDescriptor if_desc = {
    .bLength = 9, .bDescriptorType = 0x04, .bInterfaceNumber = 0, .bAlternateSetting = 0,
    .bNumEndpoints = 2, .bInterfaceClass = 0xFF, .bInterfaceSubClass = 0x43,
    .bInterfaceProtocol = 0x01, .iInterface = 0
};

static const struct EndpointDescriptor ep_high[2] = {
    { .bLength = 7, .bDescriptorType = 0x05, .bEndpointAddress = PCTL_EP_IN,
      .bmAttributes = 0x02, .wMaxPacketSize = 512, .bInterval = 0 },
    { .bLength = 7, .bDescriptorType = 0x05, .bEndpointAddress = PCTL_EP_OUT,
      .bmAttributes = 0x02, .wMaxPacketSize = 512, .bInterval = 0 },
};

static const struct EndpointDescriptor ep_full[2] = {
    { .bLength = 7, .bDescriptorType = 0x05, .bEndpointAddress = PCTL_EP_IN,
      .bmAttributes = 0x02, .wMaxPacketSize = 64, .bInterval = 0 },
    { .bLength = 7, .bDescriptorType = 0x05, .bEndpointAddress = PCTL_EP_OUT,
      .bmAttributes = 0x02, .wMaxPacketSize = 64, .bInterval = 0 },
};

/* "MSFT100", then the vendor code Windows asks for the compatible ID with. */
static struct StringDescriptor os_string __attribute__((aligned(16))) = {
    0x12, 0x03,
    { 'M', 'S', 'F', 'T', '1', '0', '0', PCTL_WCID_VENDOR_CODE }
};

/* Extended Compat ID descriptor: interface 0 is a WinUSB device. */
static const u8 compat_id[40] = {
    40, 0, 0, 0,                /* dwLength                                                   */
    0x00, 0x01,                 /* bcdVersion 1.00                                             */
    0x04, 0x00,                 /* wIndex: extended compat ID                                  */
    1,                          /* bCount                                                      */
    0, 0, 0, 0, 0, 0, 0,
    0,                          /* bFirstInterfaceNumber                                       */
    1,                          /* reserved, 1                                                 */
    'W', 'I', 'N', 'U', 'S', 'B', 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0,     /* subCompatibleID                                             */
    0, 0, 0, 0, 0, 0
};

static u8 g_ctrl_buf[64] __attribute__((aligned(64)));

/* ---- the driver -------------------------------------------------------------------------- */

static struct UsbEndpoint g_endp[3] = { { 0, 0, 0 }, { 1, 0, 0 }, { 2, 0, 0 } };
static struct UsbInterface g_intf = { 0xFFFFFFFF, 0, 1 };
static struct UsbData g_data[2];        /* high speed, full speed                              */

static struct UsbdDeviceReq g_ctrl_req;
static volatile int g_ctrl_busy;
static struct UsbdDeviceReq g_tx_req;
static struct UsbdDeviceReq g_rx_req;

static void fill(struct UsbData *d, const struct EndpointDescriptor *ep)
{
    memset(d, 0, sizeof(*d));
    memcpy(d->devdesc, &dev_desc, sizeof(dev_desc));
    d->config.pconfdesc = &d->confdesc;
    d->config.pinterfaces = &d->interfaces;
    d->config.pinterdesc = &d->interdesc;
    d->config.pendp = &d->endp[0];
    memcpy(d->confdesc.desc, &conf_desc, sizeof(conf_desc));
    d->confdesc.pinterfaces = &d->interfaces;
    d->interfaces.pinterdesc[0] = &d->interdesc;
    d->interfaces.intcount = 1;
    memcpy(d->interdesc.desc, &if_desc, sizeof(if_desc));
    d->interdesc.pendp = &d->endp[0];
    memcpy(d->endp[0].desc, &ep[0], sizeof(ep[0]));
    memcpy(d->endp[1].desc, &ep[1], sizeof(ep[1]));
}

static int ctrl_done(struct UsbdDeviceReq *req, int arg2, int arg3)
{
    (void)req; (void)arg2; (void)arg3;
    g_ctrl_busy = 0;
    return 0;
}

/* Answers a control request on endpoint 0 with `len` bytes, cut to what the host asked for. */
static void ctrl_answer(const void *data, int len, int asked)
{
    if (g_ctrl_busy)
        return;                 /* the answer before is still out: the host asks again        */
    if (len > asked)
        len = asked;
    memcpy(g_ctrl_buf, data, len);
    sceKernelDcacheWritebackRange(g_ctrl_buf, sizeof(g_ctrl_buf));
    memset(&g_ctrl_req, 0, sizeof(g_ctrl_req));
    g_ctrl_req.endp = &g_endp[0];
    g_ctrl_req.data = g_ctrl_buf;
    g_ctrl_req.size = len;
    g_ctrl_req.func = ctrl_done;
    g_ctrl_busy = 1;
    if (sceUsbbdReqSend(&g_ctrl_req) < 0)
        g_ctrl_busy = 0;
    else
        g_st.os_descriptors++;
}

static int cb_request(int arg1, int arg2, struct DeviceRequest *req)
{
    (void)arg1; (void)arg2;
    g_st.ctrl_requests++;
    /* The string 0xEE, in case the bus driver passes it on rather than answering itself. */
    if (req->bmRequestType == 0x80 && req->bRequest == 0x06 && req->wValue == 0x03EE)
        ctrl_answer(&os_string, os_string.bLength, req->wLength);
    else if ((req->bmRequestType == 0xC0 || req->bmRequestType == 0xC1) &&
             req->bRequest == PCTL_WCID_VENDOR_CODE && req->wIndex == 0x0004)
        ctrl_answer(compat_id, sizeof(compat_id), req->wLength);
    return 0;
}

static int cb_unknown(int arg1, int arg2, int arg3)
{
    (void)arg1; (void)arg2; (void)arg3;
    return 0;
}

static int cb_attach(int speed, void *arg2, void *arg3)
{
    (void)arg2; (void)arg3;
    g_st.speed = speed == 2 ? PCTL_SPEED_HIGH : PCTL_SPEED_FULL;
    g_st.generation++;
    g_st.attached = 1;
    sceKernelSetEventFlag(g_ev_rx, EV_ATTACH);
    sceKernelSetEventFlag(g_ev_tx, EV_ATTACH);
    return 0;
}

static int cb_detach(int arg1, int arg2, int arg3)
{
    (void)arg1; (void)arg2; (void)arg3;
    g_st.attached = 0;
    sceKernelSetEventFlag(g_ev_rx, EV_DETACH);
    sceKernelSetEventFlag(g_ev_tx, EV_DETACH);
    return 0;
}

static int cb_start(int size, void *args)
{
    (void)size; (void)args;
    fill(&g_data[0], ep_high);
    fill(&g_data[1], ep_full);
    return 0;
}

static int cb_stop(int size, void *args)
{
    (void)size; (void)args;
    g_st.attached = 0;
    sceKernelSetEventFlag(g_ev_rx, EV_DETACH);
    sceKernelSetEventFlag(g_ev_tx, EV_DETACH);
    return 0;
}

static struct UsbDriver g_driver = {
    PCTLUSB_DRIVER_NAME,
    3,                          /* endpoints, the control endpoint included                    */
    g_endp,
    &g_intf,
    &g_data[0].devdesc[0], &g_data[0].config,
    &g_data[1].devdesc[0], &g_data[1].config,
    &os_string,
    cb_request, cb_unknown, cb_attach, cb_detach,
    0,
    cb_start, cb_stop,
    NULL
};

/* ---- bulk transfers ---------------------------------------------------------------------- */

static int tx_done(struct UsbdDeviceReq *req, int arg2, int arg3)
{
    (void)req; (void)arg2; (void)arg3;
    sceKernelSetEventFlag(g_ev_tx, EV_DONE);
    return 0;
}

static int rx_done(struct UsbdDeviceReq *req, int arg2, int arg3)
{
    (void)req; (void)arg2; (void)arg3;
    sceKernelSetEventFlag(g_ev_rx, EV_DONE);
    return 0;
}

int drv_send(const void *data, int size)
{
    sceKernelDcacheWritebackRange(data, (size + 63) & ~63);
    memset(&g_tx_req, 0, sizeof(g_tx_req));
    g_tx_req.endp = &g_endp[1];
    g_tx_req.data = (void *)data;
    g_tx_req.size = size;
    g_tx_req.func = tx_done;
    sceKernelClearEventFlag(g_ev_tx, ~EV_DONE);
    return sceUsbbdReqSend(&g_tx_req);
}

int drv_send_result(int *sent)
{
    *sent = g_tx_req.recvsize;
    return g_tx_req.retcode;
}

int drv_recv(void *data, int size)
{
    sceKernelDcacheInvalidateRange(data, size);
    memset(&g_rx_req, 0, sizeof(g_rx_req));
    g_rx_req.endp = &g_endp[2];
    g_rx_req.data = data;
    g_rx_req.size = size;
    g_rx_req.func = rx_done;
    sceKernelClearEventFlag(g_ev_rx, ~EV_DONE);
    return sceUsbbdReqRecv(&g_rx_req);
}

int drv_recv_result(int *received)
{
    *received = g_rx_req.recvsize;
    return g_rx_req.retcode;
}

void drv_cancel_tx(void)
{
    sceUsbbdReqCancelAll(&g_endp[1]);
}

void drv_cancel_rx(void)
{
    sceUsbbdReqCancelAll(&g_endp[2]);
}

int drv_register(void)
{
    return sceUsbbdRegister(&g_driver);
}

int drv_unregister(void)
{
    return sceUsbbdUnregister(&g_driver);
}
