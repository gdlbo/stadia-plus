CC      := arm-none-eabi-gcc
OBJCOPY := arm-none-eabi-objcopy
OBJDUMP := arm-none-eabi-objdump
CFLAGS  := -mcpu=cortex-m7 -mthumb -Os -ffreestanding -nostdlib -Wall -Wextra
LDFLAGS := -T link.ld -nostdlib -Wl,--gc-sections

HEADERS := bt_hid.h usb_cdc.h controller_profile.h usb_profile_desc.h xbox_hid_descriptor.h stadia_hid_descriptor.h led_control.h assistant_ux.h bcm43458f_hcd.h

all: build/stadia_dualmode.bin

.PHONY: tri
tri: build/stadia_trimode_v6.bin

SBC_DIR := vendor/sbc_decoder
SBC_SRC := $(wildcard $(SBC_DIR)/srce/*.c)
.PHONY: audio-stream
audio-stream: build/stadia_xbox_audio_a3.bin

.PHONY: audio-jack
audio-jack: build/stadia_classic_audio_a4r1.bin

.PHONY: audio-route
audio-route: build/stadia_classic_audio_a5.bin

.PHONY: audio-start
audio-start: build/stadia_classic_audio_a6.bin

.PHONY: quad
quad: build/stadia_quad_a7.bin

.PHONY: quad-stock
quad-stock: build/stadia_quad_a8.bin

.PHONY: quad-sc
quad-sc: build/stadia_quad_a9.bin

.PHONY: quad-reconnect
quad-reconnect: build/stadia_quad_a10.bin

.PHONY: quad-assistant
quad-assistant: build/stadia_quad_a11.bin

.PHONY: xbox-ble
xbox-ble: build/stadia_quad_a12.bin
build/stadia_quad_a12.elf: CFLAGS += -DSTADIA_XBOX_BLE=1
.PHONY: dualsense-pc
dualsense-pc: build/stadia_quad_a13.bin
build/stadia_quad_a13.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1
.PHONY: mode-diag
mode-diag: build/stadia_quad_a14.bin
build/stadia_quad_a14.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1
.PHONY: ds-feedback
ds-feedback: build/stadia_quad_a15.bin
build/stadia_quad_a15.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1
build/stadia_quad_a15.elf: ds_feedback.h
.PHONY: wired-profiles
wired-profiles: build/stadia_quad_a16.bin
build/stadia_quad_a16.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1
build/stadia_quad_a16.elf: ds_feedback.h usb_wired.h
.PHONY: wired-feedback
wired-feedback: build/stadia_quad_a17.bin
build/stadia_quad_a17.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1
build/stadia_quad_a17.elf: ds_feedback.h usb_wired.h
.PHONY: stick-deadzone
stick-deadzone: build/stadia_quad_a18.bin
build/stadia_quad_a18.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A18=1
build/stadia_quad_a18.elf: ds_feedback.h usb_wired.h
.PHONY: stick-deadzone-010
stick-deadzone-010: build/stadia_quad_a19.bin
build/stadia_quad_a19.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A18=1 -DSTADIA_A19=1
build/stadia_quad_a19.elf: ds_feedback.h usb_wired.h
.PHONY: calibrated-sticks
calibrated-sticks: build/stadia_quad_a20.bin
build/stadia_quad_a20.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A20=1
build/stadia_quad_a20.elf: ds_feedback.h usb_wired.h

.PHONY: nor-a20
nor-a20: build/stadia_nor_a20.bin
build/stadia_nor_a20.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A20=1 -DSTADIA_NOR=1
build/stadia_nor_a20.elf: main.c link_nor.ld $(HEADERS) ds_feedback.h usb_wired.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 -DSTADIA_ASSISTANT_BRIGHTNESS=1 -T link_nor.ld -Wl,--gc-sections -Wl,-Map,build/stadia_nor_a20.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

.PHONY: nor-trace
nor-trace: build/stadia_nor_trace.bin
build/stadia_nor_trace.elf: CFLAGS += -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A20=1 -DSTADIA_NOR=1 -DSTADIA_NOR_TRACE=1
build/stadia_nor_trace.elf: main.c link_nor.ld $(HEADERS) ds_feedback.h usb_wired.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 -DSTADIA_ASSISTANT_BRIGHTNESS=1 -T link_nor.ld -Wl,--gc-sections -Wl,-Map,build/stadia_nor_trace.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@
build/stadia_nor_trace.bin: build/stadia_nor_trace.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

.PHONY: nor-smoke
nor-smoke: build/stadia_nor_smoke.bin
build/stadia_nor_smoke.elf: main.c link_nor.ld $(HEADERS) ds_feedback.h usb_wired.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -DSTADIA_NOR=1 -DSTADIA_NOR_SMOKE=1 -DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 -DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A20=1 -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 -DSTADIA_ASSISTANT_BRIGHTNESS=1 -T link_nor.ld -Wl,--gc-sections -Wl,-Map,build/stadia_nor_smoke.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@
build/stadia_nor_smoke.bin: build/stadia_nor_smoke.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_nor_a20.bin: build/stadia_nor_a20.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@
build/stadia_quad_a11.elf build/stadia_quad_a12.elf build/stadia_quad_a13.elf build/stadia_quad_a14.elf build/stadia_quad_a15.elf build/stadia_quad_a16.elf build/stadia_quad_a17.elf build/stadia_quad_a18.elf build/stadia_quad_a19.elf build/stadia_quad_a20.elf: main.c link_ble.ld $(HEADERS) assistant_brightness.h start_reconnect.h ble_reconnect_policy.h ble_crypto.h ble_sc_crypto.h ble_sc.h ble_hogp.h ble_stock_report.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC) vendor/tiny_aes/aes.c vendor/tiny_aes/aes.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 -DSTADIA_ASSISTANT_BRIGHTNESS=1 -T link_ble.ld -Wl,--gc-sections -Wl,-Map,$(@:.elf=.map) main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia_quad_a11.bin build/stadia_quad_a12.bin build/stadia_quad_a13.bin build/stadia_quad_a14.bin build/stadia_quad_a15.bin build/stadia_quad_a16.bin build/stadia_quad_a17.bin build/stadia_quad_a18.bin build/stadia_quad_a19.bin build/stadia_quad_a20.bin: %.bin: %.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_quad_a10.elf: main.c link_ble.ld $(HEADERS) start_reconnect.h ble_reconnect_policy.h ble_crypto.h ble_sc_crypto.h ble_sc.h ble_hogp.h ble_stock_report.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC) vendor/tiny_aes/aes.c vendor/tiny_aes/aes.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 -T link_ble.ld -Wl,--gc-sections -Wl,-Map,build/stadia_quad_a10.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia_quad_a10.bin: build/stadia_quad_a10.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_quad_a9.elf: main.c link_ble.ld $(HEADERS) start_reconnect.h ble_crypto.h ble_sc_crypto.h ble_sc.h ble_hogp.h ble_stock_report.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC) vendor/tiny_aes/aes.c vendor/tiny_aes/aes.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -DSTADIA_BLE_SC=1 -T link_ble.ld -Wl,--gc-sections -Wl,-Map,build/stadia_quad_a9.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia_quad_a9.bin: build/stadia_quad_a9.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_quad_a8.elf: main.c link_ble.ld $(HEADERS) start_reconnect.h ble_crypto.h ble_hogp.h ble_stock_report.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC) vendor/tiny_aes/aes.c vendor/tiny_aes/aes.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 -T link_ble.ld -Wl,--gc-sections -Wl,-Map,build/stadia_quad_a8.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia_quad_a8.bin: build/stadia_quad_a8.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_quad_a7.elf: main.c link_ble.ld $(HEADERS) start_reconnect.h ble_crypto.h ble_hogp.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC) vendor/tiny_aes/aes.c vendor/tiny_aes/aes.h
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -Ivendor/tiny_aes -DCBC=0 -DCTR=0 -DECB=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -DSTADIA_BLE_PROFILE=1 -T link_ble.ld -Wl,--gc-sections -Wl,-Map,build/stadia_quad_a7.map main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia_quad_a7.bin: build/stadia_quad_a7.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_classic_audio_a6.elf: main.c link_audio.ld $(HEADERS) start_reconnect.h audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -DSTADIA_START_RECONNECT=1 -T link_audio.ld -Wl,--gc-sections -Wl,-Map,build/stadia_classic_audio_a6.map main.c $(SBC_SRC) -lgcc -o $@

build/stadia_classic_audio_a6.bin: build/stadia_classic_audio_a6.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_classic_audio_a5.elf: main.c link_audio.ld $(HEADERS) audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h audio_route.h $(SBC_SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 -T link_audio.ld -Wl,--gc-sections -Wl,-Map,build/stadia_classic_audio_a5.map main.c $(SBC_SRC) -lgcc -o $@

build/stadia_classic_audio_a5.bin: build/stadia_classic_audio_a5.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_classic_audio_a4r1.elf: main.c link_audio.ld $(HEADERS) audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h audio_jack.h $(SBC_SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -DSTADIA_JACK_AUDIO=1 -T link_audio.ld -Wl,--gc-sections -Wl,-Map,build/stadia_classic_audio_a4r1.map main.c $(SBC_SRC) -lgcc -o $@

build/stadia_classic_audio_a4r1.bin: build/stadia_classic_audio_a4r1.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_xbox_audio_a3.elf: main.c link_audio.ld $(HEADERS) audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h a2dp_sink.h a2dp_output.h audio_pcm.h $(SBC_SRC)
	@mkdir -p build
	$(CC) $(CFLAGS) -ffunction-sections -fdata-sections -fwrapv -I$(SBC_DIR)/include -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 -T link_audio.ld -Wl,--gc-sections -Wl,-Map,build/stadia_xbox_audio_a3.map main.c $(SBC_SRC) -lgcc -o $@

build/stadia_xbox_audio_a3.bin: build/stadia_xbox_audio_a3.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

# Stage A1 is a separately named opt-in hardware probe, NOT working A2DP.
.PHONY: audio-probe
audio-probe: build/stadia_xbox_audio_a1.bin

# Stage A2 adds an explicit bounded LOCAL output test, still no Bluetooth audio.
.PHONY: audio-tone
audio-tone: build/stadia_xbox_audio_a2.bin

build/stadia_xbox_audio_a2.elf: main.c link.ld $(HEADERS) audio_probe.h audio_probe_i2c.h audio_tone.h audio_tone_i2c.h audio_tone_hw.h
	@mkdir -p build
	$(CC) $(CFLAGS) -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_AUDIO_TONE=1 $(LDFLAGS) -Wl,-Map,build/stadia_xbox_audio_a2.map main.c -o $@

build/stadia_xbox_audio_a2.bin: build/stadia_xbox_audio_a2.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_xbox_audio_a1.elf: main.c link.ld $(HEADERS) audio_probe.h audio_probe_i2c.h
	@mkdir -p build
	$(CC) $(CFLAGS) -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 -DSTADIA_XBOX_AUDIO_PROBE=1 $(LDFLAGS) -Wl,-Map,build/stadia_xbox_audio_a1.map main.c -o $@

build/stadia_xbox_audio_a1.bin: build/stadia_xbox_audio_a1.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_trimode_v6.elf: main.c link.ld $(HEADERS)
	@mkdir -p build
	$(CC) $(CFLAGS) -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 $(LDFLAGS) -Wl,-Map,build/stadia_trimode_v6.map main.c -o $@

build/stadia_trimode_v6.bin: build/stadia_trimode_v6.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

# Separate opt-in Windows/Steam generic Bluetooth identity. Does not overwrite
# the previously tested image or change the wired XUSB descriptor/report format.
.PHONY: pc
pc: build/stadia_dualmode_pc.bin

build/stadia_dualmode_pc.elf: main.c link.ld $(HEADERS)
	@mkdir -p build
	$(CC) $(CFLAGS) -DSTADIA_PC_GENERIC=1 $(LDFLAGS) -Wl,-Map,build/stadia_dualmode_pc.map main.c -o $@

build/stadia_dualmode_pc.bin: build/stadia_dualmode_pc.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

build/stadia_dualmode.elf: main.c link.ld $(HEADERS)
	@mkdir -p build
	$(CC) $(CFLAGS) $(LDFLAGS) -Wl,-Map,build/stadia_dualmode.map main.c -o $@

build/stadia_dualmode.bin: build/stadia_dualmode.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

disasm: build/stadia_dualmode.elf
	$(OBJDUMP) -d $<

clean:
	rm -rf build
