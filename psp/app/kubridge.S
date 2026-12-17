/*
 * The one KUBridge function the app uses: loading its kernel module (pctlusb.prx) from user
 * mode. KUBridge is part of custom firmware such as ARK-4. Without it the call returns an
 * error and the app falls back to sceKernelLoadModule.
 */
	.set noreorder

#include "pspimport.s"

	IMPORT_START "KUBridge",0x40090000
	IMPORT_FUNC  "KUBridge",0x4C25EA72,kuKernelLoadModule
