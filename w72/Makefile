# The W72's images: `./fetch.sh && make`.  Needs arm-none-eabi-gcc.
CC := arm-none-eabi-gcc
N := nxp
DEV := $(N)/devices/MCXW/MCXW727A
DRV := $(N)/core/drivers

NXP_C := $(addprefix $(N)/sss/src/sscp/,fsl_sscp_mu.c fsl_sss_sscp.c fsl_sss_mgmt.c) \
	$(DRV)/common/fsl_common.c $(DRV)/common/fsl_common_arm.c $(DRV)/elemu/fsl_elemu.c \
	$(DRV)/flash_k4/fsl_k4_controller.c $(DRV)/flash_k4/fsl_k4_flash.c \
	$(DRV)/gpio/fsl_gpio.c $(DRV)/lpspi/fsl_lpspi.c \
	$(N)/devices/MCXW/MCXW727C/drivers/fsl_clock.c $(DEV)/system_MCXW727A_cm33_core0.c
START := $(DEV)/gcc/startup_MCXW727A_cm33_core0.S
OURS := src/enclave.c target/board.c

CPPFLAGS := -DCPU_MCXW727AMFTA_cm33_core0 -DNDEBUG -DELEMU_HAS_LOADABLE_FW=1 -D__STARTUP_CLEAR_BSS \
	-DCONFIG_MCUX_SECURE_SUBSYSTEM_SESSION_ID=1u -DSSS_CONFIG_FILE='"fsl_sss_config_elemu.h"' \
	-DSSCP_CONFIG_FILE='"fsl_sscp_config_elemu.h"' -Isrc -Itarget \
	$(addprefix -isystem ,$(N)/sss/inc $(N)/sss/inc/elemu $(N)/sss/firmware \
	$(addprefix $(DRV)/,common elemu flash_k4 gpio lpspi port) $(DEV) \
	$(N)/devices/MCXW/periph3 $(N)/devices/MCXW/MCXW727C/drivers $(N)/cmsis/Core/Include)
ARCH := -mcpu=cortex-m33 -mthumb -mfloat-abi=hard -mfpu=fpv5-sp-d16
CFLAGS := $(ARCH) -std=gnu11 -Os -g -ffunction-sections -fdata-sections -fno-common
LDFLAGS := $(ARCH) -T $(DEV)/gcc/mcxw727_cm33_core0_flash.ld -Wl,--gc-sections \
	-Wl,--defsym=__stack_size__=0x4000 --specs=nano.specs --specs=nosys.specs

all: build/w72.bin build/w72-bench.bin

build/nxp/%.o: $(N)/%.c
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(CFLAGS) -w -c $< -o $@
build/nxp/%.o: $(N)/%.S
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(ARCH) -c $< -o $@
build/%.o: %.c $(wildcard src/*.h target/*.h)
	@mkdir -p $(@D)
	$(CC) $(CPPFLAGS) $(CFLAGS) -Wall -Wextra -Werror -c $< -o $@

COMMON := $(patsubst $(N)/%.c,build/nxp/%.o,$(NXP_C)) \
	$(patsubst $(N)/%.S,build/nxp/%.o,$(START)) $(OURS:%.c=build/%.o) build/src/device.o
build/w72.elf: $(COMMON) build/target/main.o
build/w72-bench.elf: $(COMMON) build/src/bench.o build/target/bench_main.o
build/%.elf:
	$(CC) $(LDFLAGS) $^ -o $@
	arm-none-eabi-size $@
build/%.bin: build/%.elf
	arm-none-eabi-objcopy -O binary $< $@
	@test $$(stat -c %s $@) -lt $$((0x1FE000)) || { echo "$@ reaches the pairing sector"; rm $@; exit 1; }

clean:
	rm -rf build
.PHONY: all clean
.SECONDARY:
