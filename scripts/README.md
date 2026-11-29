# scripts/

Host-side helpers. They run on the PC that builds or flashes the image, never on the stick's live system.

| Script | What it does |
|---|---|
| `flash.sh` | Writes the ISO to a USB stick and adds the LUNADATA partition for the vault. |
| `flash-check.sh` | Tests `flash.sh` on a regular file (no root, no real disk). |
| `prepare.sh` | Extracts the PXE files (kernel, initramfs, image) from the ISO. |
| `ventoy.sh` | Copies the ISO to a Ventoy stick as `/arch-luna.iso` and sets `ventoy.json` to boot it at once, with no menu. |
| `ipxe.sha256` | Pinned hashes of the iPXE binaries used by PXE. |

## ventoy.sh

```
scripts/ventoy.sh <iso> <ventoy-mountpoint>    # e.g. scripts/ventoy.sh out/arch-luna-2026.11.26-x86_64.iso /media/you/Ventoy
```

Needs `jq`. It refuses a mount point that has no `ventoy/` folder and whose partition is not labelled `Ventoy`. Then it
copies the ISO to `/arch-luna.iso` (through `arch-luna.iso.part`, renamed when complete) and merges `/ventoy/ventoy.json`:
`control` gets `VTOY_DEFAULT_IMAGE=/arch-luna.iso`, `VTOY_MENU_TIMEOUT=0` and `VTOY_SECONDARY_BOOT_MENU=0`, replacing those
three keys only. Other keys, plugins and control entries are kept; an invalid `ventoy.json` is refused and left as it is.
No root beyond what the copy needs. The other ISOs on the stick are unreachable from the menu while these keys are set.

## flash.sh

```
sudo scripts/flash.sh <iso> <device>        # e.g. sudo scripts/flash.sh out/arch-luna-2026.11.26-x86_64.iso /dev/sdb
```

1. Checks: the ISO is an ISO 9660 image with an MBR table; `<device>` is a whole disk under `/dev` (not a partition);
   it is not an NVMe disk; it is removable (`/sys/block/<name>/removable` is 1) or on the USB transport (`lsblk` TRAN);
   no partition of it is mounted (this covers the disk that holds `/` and swap); it is big enough for the ISO and the
   64 MiB partition.
2. Saved configuration: if the disk has a `LUNADATA` partition with `moonlight/conf.tar.enc`, its size and date are shown
   and you are asked `Keep the saved configuration (vault)? [Y/n]` (default yes). Keeping copies `conf.tar.enc` (and
   `conf.tar.enc.bak`) with mtools at the partition's byte offset: never mounted, never decrypted. The copy goes to a 0700
   temp dir, is written into the new `LUNADATA`, and is checked by SHA-256 before the ISO is written and again on the
   device after the write. Needs `mtools` (`mcopy`, `mmd`, `mdir`) only when such a partition exists; without it the script
   refuses before writing. A failure after the ISO is written keeps the copy and prints its path.
3. Shows the model, serial and size of the disk, and asks you to type the device name (for example `sdb`) to confirm.
   Anything else aborts with nothing written. After the answer, every check of step 1 runs again, and the disk's identity
   (sysfs path, device number, model, serial, size) must equal the one shown before the prompt. If another disk took the
   name while the prompt was open, nothing is written.
3. `dd` writes the ISO (`conv=fsync,notrunc`), then `sfdisk --append` adds partition 3 (type `c`, FAT32 LBA), starting
   at the first 1 MiB boundary after the ISO. The script checks that the ISO partitions are still listed as before.
4. Formats the partition as FAT32 with label `LUNADATA` (`mkfs.fat` in a temporary file, copied to the partition offset,
   so no loop device or mount is needed).
5. Reads the ISO region back from the device and compares its SHA-256 with the ISO's. Before each read-back the device's
   cached blocks are dropped (`blockdev --flushbufs`), so the hash comes from the stick. The MBR partition table is left out
   of that hash, because step 3 writes the new entry there; the table is checked on its own in step 3.

Where the vault goes: Luna (`luna/src/adapters/vault/locate.rs`) finds a `LUNADATA` partition on the same disk as the ISO,
by the label `/dev/disk/by-label/LUNADATA`, and mounts only that partition (`moon-usb up <partition>`). The label and
the FAT32 filesystem are what that locator needs; the partition must be the only `LUNADATA` on the stick.

Environment:

- `FLASH_TARGET_FILE=1`: the device argument is a regular file (never under `/dev`). The mount checks are skipped, and
  the sysfs checks run only when `FLASH_SYSFS` is set. Every other check and the hash check still run. Needs no root.
  For tests only.
- `FLASH_SYSFS=<dir>`: replaces `/sys` for the sysfs checks (disk known, not a partition, removable or USB). It is
  honoured only with `FLASH_TARGET_FILE=1`; without test mode it is ignored with a warning, and the real `/sys` is used.
- `FLASH_TEST_SWAP=1`: only with `FLASH_TARGET_FILE=1`. Replaces the target file after the prompt, to test the identity
  check.

## flash-check.sh

Runs `flash.sh` in file mode on a copy of the ISO, under `$FLASH_TEST_DIR` (default
`/mnt/Data/Apps/moonlight-iso/flash-test`), and checks:

- refusals fail with a clear message and leave the target unchanged: an NVMe path, a non-removable disk (fake sysfs), a
  partition instead of a disk, `FLASH_SYSFS` ignored outside test mode, a `/dev` path in file mode, a target that is too
  small, a wrong or missing confirmation, a file that is not an ISO, and a target replaced after the prompt (identity
  changed, `FLASH_TEST_SWAP=1`);
- the partition table has the ISO partitions unchanged and a new FAT32 partition (type `c`) of 64 MiB after the ISO;
- `file -s` and `blkid` read the partition as FAT32 with label `LUNADATA`;
- the ISO region hash (MBR table aside) equals the ISO's, and only the MBR table bytes changed.

```
scripts/flash-check.sh            # uses FLASH_CHECK_ISO, or the first out/*.iso
```

The copied ISO and the target image are deleted at the end; set `FLASH_CHECK_KEEP=1` to keep them.
