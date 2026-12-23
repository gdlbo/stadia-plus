# Firmware payload build. Flags mirror ../tools/build.ps1, which also
# packages the bootable NOR image; this Makefile only produces the raw
# 1 MiB payload (and runs the host tests).
#
#   make            production payload (no CDC console)
#   make diag       payload with the CDC serial console
#   make test       host-side C and Python tests
#   make clean

CC      := arm-none-eabi-gcc
OBJCOPY := arm-none-eabi-objcopy
HOSTCC  ?= cc
PYTHON  ?= python3

SBC_DIR := vendor/sbc_decoder
SBC_SRC := $(wildcard $(SBC_DIR)/srce/*.c)
HEADERS := $(wildcard *.h)

# Feature set of the shipped firmware. Keep in sync with build.ps1.
DEFINES := \
	-DSTADIA_XBOX_BLE=1 -DSTADIA_DS_PC=1 -DSTADIA_MODE_DIAG=1 \
	-DSTADIA_A15=1 -DSTADIA_A16=1 -DSTADIA_A17=1 -DSTADIA_A20=1 \
	-DSTADIA_NOR=1 -DSTADIA_TRIMODE=1 -DSTADIA_PC_GENERIC=0 \
	-DSTADIA_NVM_ENABLE=1 \
	-DSTADIA_XBOX_AUDIO_PROBE=1 -DSTADIA_XBOX_A2DP=1 \
	-DSTADIA_JACK_AUDIO=1 -DSTADIA_JACK_ROUTE=1 \
	-DSTADIA_START_RECONNECT=0 \
	-DSTADIA_BLE_PROFILE=1 -DSTADIA_BLE_STOCK_REPORT=1 \
	-DSTADIA_BLE_SC=1 -DSTADIA_BLE_RECONNECT_FIX=1 \
	-DSTADIA_ASSISTANT_BRIGHTNESS=1 \
	-DCBC=0 -DCTR=0 -DECB=1

CFLAGS := -mcpu=cortex-m7 -mthumb -Os -ffreestanding -nostdlib \
	-Wall -Wextra -ffunction-sections -fdata-sections -fwrapv \
	-I$(SBC_DIR)/include -Ivendor/tiny_aes -Ibuild

# a20_tuning.h reads the build identifier from build/build_id.h;
# build.ps1 writes the real one, this stub only keeps `make` working.
build/build_id.h:
	@mkdir -p build
	@echo '#define STADIA_BUILD_ID "0.0.0+make"' > $@

build/stadia-plus.elf: main.c link_nor.ld $(HEADERS) $(SBC_SRC) \
		vendor/tiny_aes/aes.c build/build_id.h
	@mkdir -p build
	$(CC) $(CFLAGS) $(DEFINES) -DSTADIA_PRODUCTION_NO_CDC=1 \
		-T link_nor.ld -Wl,--gc-sections -Wl,-Map,build/stadia-plus.map \
		main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/stadia-plus-diag.elf: main.c link_nor.ld $(HEADERS) $(SBC_SRC) \
		vendor/tiny_aes/aes.c build/build_id.h
	@mkdir -p build
	$(CC) $(CFLAGS) $(DEFINES) \
		-T link_nor.ld -Wl,--gc-sections -Wl,-Map,build/stadia-plus-diag.map \
		main.c $(SBC_SRC) vendor/tiny_aes/aes.c -lgcc -o $@

build/%.bin: build/%.elf
	$(OBJCOPY) -O binary $< $@
	@ls -lh $@

.PHONY: all diag test clean
all: build/stadia-plus.bin
diag: build/stadia-plus-diag.bin

TEST_C := $(wildcard test_*.c)
TEST_PY := $(wildcard test_*.py)

test:
	@mkdir -p build/tests
	@for t in $(TEST_C); do \
		echo "== $$t"; \
		$(HOSTCC) -std=c11 -Wall -Wextra -I. $$t -o build/tests/$${t%.c} && \
		build/tests/$${t%.c} || exit 1; \
	done
	@for t in $(TEST_PY); do \
		echo "== $$t"; \
		$(PYTHON) $$t || exit 1; \
	done
	@echo "all host tests passed"

clean:
	rm -rf build
