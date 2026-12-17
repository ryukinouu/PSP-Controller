/*
 * The protocol's message sizes as the C compiler lays them out, for the PC's tests: the Rust
 * encoder and decoder must agree with pctl_proto.h byte for byte. Not built for the PSP.
 */
#include <stddef.h>
#include "pctl_proto.h"

#define FIELD(type, field) (unsigned)offsetof(type, field)

/* Each message's size, then the offset of some of its fields, in a fixed order. */
unsigned pctl_layout(unsigned *out, unsigned room)
{
    const unsigned values[] = {
        sizeof(pctl_hdr), sizeof(pctl_hello), sizeof(pctl_hello_reply), sizeof(pctl_state),
        sizeof(pctl_frame_hdr), sizeof(pctl_audio_hdr), sizeof(pctl_ping), sizeof(pctl_bye),
        sizeof(pctl_input), sizeof(pctl_stats),
        FIELD(pctl_hello_reply, max_message), FIELD(pctl_hello_reply, takeover),
        FIELD(pctl_state, target), FIELD(pctl_state, note),
        FIELD(pctl_frame_hdr, tiles), FIELD(pctl_frame_hdr, flags),
        FIELD(pctl_input, lx), FIELD(pctl_input, frame_shown),
        FIELD(pctl_stats, fps_x10), FIELD(pctl_stats, audio_underruns), FIELD(pctl_stats, latency_ms),
        FIELD(pctl_stats, battery), FIELD(pctl_stats, rx_chunk), FIELD(pctl_stats, rx_errors),
    };
    unsigned i, n = sizeof(values) / sizeof(values[0]);

    for (i = 0; i < n && i < room; i++)
        out[i] = values[i];
    return n;
}
