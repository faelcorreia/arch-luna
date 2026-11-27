# scripts/

Host-side helpers. They run on the PC that builds or flashes the image, never on the stick's live system.

| Script | What it does |
|---|---|
| `flash.sh` | Writes the ISO to a USB stick and adds the LUNADATA partition for the vault. |
| `flash-check.sh` | Tests `flash.sh` on a regular file (no root, no real disk). |
| `prepare.sh` | Extracts the PXE files (kernel, initramfs, image) from the ISO. |
| `ipxe.sha256` | Pinned hashes of the iPXE binaries used by PXE. |

## flash.sh

```
sudo scripts/flash.sh <iso> <device>        # e.g. sudo scripts/flash.sh out/arch-luna-2026.11.26-x86_64.iso /dev/sdb
```

1. Checks: the ISO is an ISO 9660 image with an MBR table; `<device>` is a whole disk under `/dev` (not a partition);
   it is not an NVMe disk; it is removable (`/sys/block/<name>/removable` is 1) or on the USB transport (`lsblk` TRAN);
   no partition of it is mounted (this covers the disk that holds `/` and swap); it is big enough for the ISO and the
   64 MiB partition.
2. Asks you to type the device name (for example `sdb`) to confirm. Anything else aborts with nothing written.
3. `dd` writes the ISO (`conv=fsync,notrunc`), then `sfdisk --append` adds partition 3 (type `c`, FAT32 LBA), starting
   at the first 1 MiB boundary after the ISO. The script checks that the ISO partitions are still listed as before.
4. Formats the partition as FAT32 with label `LUNADATA` (`mkfs.fat` in a temporary file, copied to the partition offset,
   so no loop device or mount is needed).
5. Reads the ISO region back from the device and compares its SHA-256 with the ISO's. The MBR partition table is left out
   of that hash, because step 3 writes the new entry there; the table is checked on its own in step 3.

Where the vault goes: Luna (`luna/src/adapters/vault/locate.rs`) finds a `LUNADATA` partition on the same disk as the ISO,
by the label `/dev/disk/by-label/LUNADATA`, and mounts only that partition (`moon-usb up <partition>`). The label and
the FAT32 filesystem are what that locator needs; the partition must be the only `LUNADATA` on the stick.

Environment:

- `FLASH_TARGET_FILE=1`: the device argument is a regular file (never under `/dev`). The removable, sysfs and mount
  checks are skipped; every other check and the hash check still run. Needs no root. For tests only.
- `FLASH_SYSFS=<dir>`: replaces `/sys` for the removable check (tests only).

## flash-check.sh

Runs `flash.sh` in file mode on a copy of the ISO, under `$FLASH_TEST_DIR` (default
`/mnt/Data/Apps/moonlight-iso/flash-test`), and checks:

- refusals fail with a clear message and leave the target unchanged: an NVMe path, a non-removable disk (fake sysfs), a
  partition instead of a disk, a `/dev` path in file mode, a target that is too small, a wrong or missing confirmation,
  a file that is not an ISO;
- the partition table has the ISO partitions unchanged and a new FAT32 partition (type `c`) of 64 MiB after the ISO;
- `file -s` and `blkid` read the partition as FAT32 with label `LUNADATA`;
- the ISO region hash (MBR table aside) equals the ISO's, and only the MBR table bytes changed.

```
scripts/flash-check.sh            # uses FLASH_CHECK_ISO, or the first out/*.iso
```

The copied ISO and the target image are deleted at the end; set `FLASH_CHECK_KEEP=1` to keep them.
