# Removable storage

Filepad talks to UDisks2, the system service that manages disks, directly over the system D-Bus with `zbus` (pure Rust). Nothing is bundled for it and no helper process runs. Before 0.1.42 it used GIO's volume monitor through a bundled, patched GVfs helper on an app-private session bus (#96).

## Discovery

`platform/storage/udisks.rs` runs one thread with a system-bus connection:

1. It subscribes to every signal from `org.freedesktop.UDisks2` and to `NameOwnerChanged` for that name, before asking for anything, so nothing is missed.
2. It reads the full state once with `ObjectManager.GetManagedObjects`.
3. It keeps a model of each object's Block, Filesystem, Drive and Loop properties up to date from `InterfacesAdded`, `InterfacesRemoved` and `PropertiesChanged`, and wakes the UI only when the list of drives actually changes. There is no polling and no timer: an idle Filepad doesn't redraw for storage.
4. When `udisksd` restarts (a new owner of the name), it reads the full state again.

**What's listed** (what GVfs used to decide):
- A block device with a filesystem: `IdUsage` is `filesystem`, so a locked LUKS volume isn't listed; once it's unlocked elsewhere, its cleartext device appears, with the drive found through `CryptoBackingDevice`.
- Not `HintIgnore` or `HintSystem`, so internal partitions stay hidden.
- On a drive that's `Removable` or `MediaRemovable`, or connected by `usb` or `sdio` (SD cards).
- Loop devices only with `HintAuto`, and only if UDisks names a drive for them, which it normally doesn't, so in practice none are listed.

**Names:** `IdLabel`, else the size the way GLib formats it, as GVfs did: "31.9 GB Volume". **Mount path:** the first of `Filesystem.MountPoints`.

**Identity:** each appearance of a block device gets an opaque ID (`volume-N`), dropped when its Block interface goes away. A replacement drive at the same object path (`/org/freedesktop/UDisks2/block_devices/sdb1`) is a new volume, so a late reply for the old one can't open the new one.

## Mounting

Selecting an unmounted drive calls `Filesystem.Mount` with no options on a short-lived thread, with a ten-minute method timeout because polkit may ask for a password. The reply carries the mount path. UDisks updates `MountPoints` before it replies, and messages from one sender arrive in order, so the mounted state usually finishes the open before the reply does. A refusal shows UDisks's own message ("Not authorized to perform operation"). There's no cancelling a D-Bus call: a removed drive's pending open is dropped, and its late reply is ignored.

`platform/storage.rs` keeps its API (`Storage::spawn/volumes/mount/poll`, `Volume`, `MountRequest`, `Update`). Repeated requests share one operation; a mounted volume satisfies its pending open even when another program mounted it.

The browser keeps a separate optional intent to open an operation's result. Explicit navigation or opening an embedded app clears it; refreshing the current folder preserves it. Selecting another drive replaces it. Automatically returning Home after a different drive is removed preserves that intent too.

## Removing safely

A drive's sidebar row carries a ≡ mark: Start (or a right-click) on it opens a drive popup with **Remove safely**, and while you browse a removable drive the grid's action tiles end with the same action. It follows Nautilus's eject button: one action, no separate Unmount.

Each volume carries the UDisks drive it's on, so these checks cover every listed partition of that drive, symlinked paths included. Filepad refuses while any job runs (a queued extract only names its destination once it starts), while one of its partitions is still mounting (the plan would find nothing to unmount and the mount would land afterwards), or while the terminal's shell is on the drive. Once the request is under way it drops a clipboard staged from the drive and leaves the drive for Home if it's being browsed, so its own folder watcher and listing don't keep it busy. Selecting the drive again meanwhile says it's being removed instead of mounting it. The Remove safely tile is decided when a folder's listing is applied, so a drive list that changes while you're inside a folder can't shift the selection onto it. Then, on a short-lived thread with the same ten-minute timeout (polkit may ask):

1. It reads the current state with `GetManagedObjects` and finds the drive behind the volume (through `CryptoBackingDevice` for an unlocked LUKS volume).
2. It unmounts every mounted filesystem on that drive (`Filesystem.Unmount`), not just the one selected, in object-path order.
3. It locks every unlocked encrypted partition on it (`Encrypted.Lock`).
4. It powers the drive off if it `CanPowerOff` (USB sticks), else ejects it if it's `Ejectable` (card readers). A failure here is ignored: everything is already unmounted, so the drive is safe to pull. The Deck's internal SD slot supports neither, so there it's an unmount.

Only the first mount point of each filesystem is unmounted, and LVM inside LUKS isn't followed, so such a drive reports UDisks's error rather than being powered off. The popup names any other partitions that go with the drive ("also removes SAVES"). The sidebar row reads "· Removing…" meanwhile, and the top bar then says "USB Games can be removed now", or "Couldn't remove USB Games safely: …" with UDisks's own message, such as "target is busy" when another program still has files open there. A failed unmount stops before locking or powering off.

## Without UDisks

With no system bus or no UDisks2, the top bar says once "Removable drives are unavailable: …" and the sidebar lists no drives; everything else works.

## Validation

- Whole-app tests drive the browser through a recording backend (18 scenarios: hot-plug, pending opens, removal during an open, symlinks, popups, embedded apps).
- Whole-app tests for removing a drive: Start on its row, the grid tile while browsing it, leaving it first without the "removed or unmounted" message, a failure shown with its reason, and refusal while a job uses it.
- `platform/storage/udisks/tests.rs` runs the real client against a fake UDisks2 service on a private `dbus-daemon`, speaking UDisks's public API: the filtering rules (USB stick, unlabelled SD card, internal partition, locked and unlocked LUKS, loop device), mounting with the mounted state arriving before a held reply, a refused mount, removal during a mount with its late reply ignored, a replacement at the same object path, `udisksd` restarting, and no bus at all; and Remove safely: every mounted filesystem on the drive unmounted, its LUKS partition locked and the drive powered off, a busy unmount stopping there with UDisks's message, and a card reader ejected while an SD slot is only unmounted.
- Physical USB sticks, SD cards, LUKS and Steam Deck checks are in the release checklist.
