# Release checklist

Run on a Steam Deck with the AppImage from the release build, before tagging. Automated tests cover the file operations, the app's behaviour and a desktop run; these are the parts only real hardware and Steam can check.

## Gaming Mode, undocked

- [ ] Filepad fills the screen at the right size: no huge UI, nothing cut off.
- [ ] At 100% zoom the grid shows 7 tiles a row, and full rows end flush with the scrollbar.
- [ ] The built-in controls work, and each press acts once.
- [ ] An external pad (e.g. the 8BitDo) also acts once per press, not twice.
- [ ] A Joy-Con pair also acts once per press (Steam merges it; the physical halves must be ignored).
- [ ] Holding a direction repeats; the right stick scrolls the terminal and moves the editor's cursor.
- [ ] Steam's keyboard (Steam+X) types into Rename, the editor and the terminal, with Filepad's keyboard shown and hidden, without duplicate input or presses on covered keys.
- [ ] Filepad's on-screen keyboard: rename a file, edit and save a text file, and run a command (with Tab completion and Ctrl+C) using only the controller. Holding A repeats letters and Backspace; Shift, Ctrl, Alt and Caps stay on until pressed again.
- [ ] The keyboard's Copy/Cut/Paste reach the system clipboard in Gaming Mode and Desktop Mode, and terminal Paste works in a bracketed-paste shell.
- [ ] Launched through Steam, opening the terminal and running commands show no `ld.so` / `gameoverlayrenderer.so` errors. Exit and reopen the terminal to repeat the startup check; Filepad's own Steam overlay still works.
- [ ] Exit in the sidebar closes Filepad; quitting with unsaved edits asks first.
- [ ] In Desktop Mode, open a text file in Filepad's editor and in Kate. Change and save it in Kate, then edit and Save in Filepad: it asks Cancel, Reload or Overwrite with Cancel highlighted, the question in yellow, Reload in yellow and Overwrite in red. Make the conflict again for each answer: Cancel keeps your text, Reload shows Kate's and lands on Save, Overwrite writes yours. Save with no edits says there's nothing to save and leaves Kate's change on disk. Open a text file of nearly 1 MB from the SD card: it opens without freezing (a spinner may show briefly).
- [ ] Sidebar folders: a fresh install shows Home and Downloads under Settings, Root, Trash and any drives. Add a folder from its menu, rename it, move it with Start → Move (Up/Down, A drops, B puts it back) and remove it; the changes survive a restart. With more folders than fit, the last row reads More…, which lists them all, scrolls, and B returns. Docked and undocked, the drives and Exit stay visible.
- [ ] Copy and paste a large file: the Mover's progress ring moves and quitting is refused meanwhile.
- [ ] Item popup: at 100% zoom every option fits without scrolling (four columns). Options that don't apply are greyed out in place, never missing, so positions don't shift between a file and a folder; A on a greyed one says to use Enable all, and Enable all lets it try and fail with a reason. Every popup dims the screen strongly behind it.
- [ ] The popup goes by name first: a `.txt` offers Edit, a `.mkv` Play, a `.zip` Extract. A file with no extension is read: a downloaded AppImage or script offers Make executable, an extensionless video Play, an extensionless zip Extract. Pressing Start on files on an SD card and a USB stick feels instant.
- [ ] Open a folder and immediately press A, Start, Up, Down and Right several times: nothing from the folder left behind opens (no Paste popup or item popup for the old folder), and the new folder appears with its first item selected.
- [ ] On a slow USB stick or the SD card, press Start on a file with no extension, Make executable a script, Run an AppImage and open the terminal: each acts at once or shows a card with a spinner after a moment ("Reading the file…", "Starting the program…"), B closes the card, and nothing ever freezes the screen.
- [ ] New folder twice in the same folder: the second, left as suggested, is created as `New folder (2)` and the top bar says the name was taken. Copy a file and plain Paste it into another folder that holds a file with the same name: nothing is copied and the top bar says "Something called X is already here".
- [ ] Hold A on an on-screen key while pressing B or Start: the keyboard hides or the press goes where it should, and no extra key or Create is pressed.
- [ ] Back and the folder action tiles occupy their own grid rows at 50%, 100% and 200% zoom. Up/Down crosses into the file rows; Left from their first column enters the sidebar.
- [ ] Insert a USB drive and SD card: both appear by label in the sidebar within a few seconds. Open mounted and unmounted filesystems; denied mounts show an error and leave the browser usable.
- [ ] UDisks2 directly: an exFAT and an ext4 USB stick and the SD card each appear once (the SD card not twice alongside SteamOS's own automount) and open, in Gaming Mode and Desktop Mode. An unlabelled drive reads like "31.9 GB Volume".
- [ ] Swap one stick for another quickly in the same port: the new one appears as a new drive and a pending open of the old one doesn't open it.
- [ ] A locked LUKS stick isn't listed; after unlocking it in the desktop it appears and opens.
- [ ] Remove safely, from Start on a drive row and from the tile while browsing it: a USB stick unmounts and powers off (its light goes out), the SD card unmounts, and the top bar says it can be removed. With the terminal in the drive, or a copy to it running, it's refused; with a desktop app holding a file open there, UDisks's "target is busy" is shown. Check whether Steam reacts to the SD card being unmounted in Gaming Mode.
- [ ] On a desktop with a second internal disk, its partitions aren't listed.
- [ ] Idle with a drive plugged in: Filepad draws no frames (no storage polling).
- [ ] While one drive awaits mount authorization, unplug and reconnect another: its sidebar entry updates. Navigate away and revisit the original drive: it shares the pending mount without another authorization request. Select a different unmounted drive; only the most recently selected drive opens or reports an error.
- [ ] Mount a drive and immediately remove it: the explorer returns Home. While a drive awaits authorization, remove it and insert a replacement at the same device path; the old request must not open the replacement. An independently mounted second drive opens without waiting for the first authorization prompt.
- [ ] Open Paste on a removable drive, remove it, then confirm: the popup closes and no operation is redirected into Home.
- [ ] Remove or unmount the drive being browsed: its sidebar entry updates and the explorer returns Home without closing an open editor or losing unsaved text. Repeat through a symlink to the drive, and while a sidebar setting is highlighted; selection stays on that setting.
- [ ] Copy an AppImage, a script and a folder to a FAT32 and an exFAT stick: the copy succeeds even though the drive can't store the modes, and files and folders keep their modification times. Extract a zip there too.
- [ ] Extract a `.7z`, a `.tar.gz`, a `.tar.xz` and a `.tar.zst` downloaded from the web (an emulator or mod release): each lands in one folder named after it, with executables still runnable.
- [ ] Extract a RAR downloaded from the web (a Windows mod or patch), a `.cbr` comic, a multi-part set (`.part1.rar`, or `.rar` with `.r00`, `.r01`) from its first part, and a password-protected RAR: each lands in one folder named after it (the set without `.part1`), a later part says to extract the first one, and the password is asked inside the Mover.
- [ ] Extract a single compressed file, such as a `.img.gz` or `.iso.xz` emulator image or a `.log.gz`: it comes out as the one file next to it (`game.img`), not inside a folder, and Extract (rename) gives `game (2).img` when it's already there.
- [ ] Extract a password-protected zip and 7z (one made with 7-Zip's "Encrypt file names") together with an unlocked one: the unlocked one is extracted first, then the Mover asks for the password, the on-screen keyboard types into it, Show reveals what was typed, a wrong password asks again, and Skip leaves that archive out with nothing behind.
- [ ] Copy a large game folder to the SD card: the Mover shows the speed and time left. B asks before stopping and B again keeps going; Cancel then Stop removes the partial copy and lists what was and wasn't copied. Leave a long copy running with the screen off past the Deck's suspend timeout: it doesn't sleep mid-copy (Gaming Mode and Desktop Mode).
- [ ] Cut a large folder in Home and Paste it on the SD card (a move across drives): everything arrives, with the same sizes, and the folder is gone from Home. Repeat with a USB stick. Cut and Paste within the same drive is instant.
- [ ] Cancel a move to the SD card partway (B, then Stop): every original is still in Home, untouched, and only the partial copy on the card is removed.
- [ ] Cut a folder and Paste (overwrite) it onto a folder with the same name on the SD card: the contents merge, files with the same name are replaced, and the source folder is gone.
- [ ] Cut a folder holding many files and Paste (overwrite) it onto a folder with the same name on the SD card, then Stop partway: the bottom bar says "Cancelled moving X after part of it had moved" and the clipboard tile reads Clipboard empty. Do it again with two such folders ticked in select mode, each with a same-named folder on the card: the one stopped partway reads "Partly moved, then stopped" in the list. Cut a single large file, Paste it onto the SD card and Stop partway: nothing moved, and it's still staged.
- [ ] Delete a single small file: no Mover flashes up, and the top bar says it was deleted.
- [ ] Trash a file in Home and a folder on the SD card, then open Trash in the sidebar: both are listed, newest first, with where they came from. Restore puts each back; Delete and Empty trash remove them forever (Empty trash asks first). Check that Dolphin's Trash agrees in Desktop Mode.
- [ ] Create, rename and delete files in the open folder from the terminal and from a desktop app: the grid updates within a moment and keeps the highlighted item.

## Steam and permissions

- [ ] Update check: online, Settings → Updates reads "This is the latest version" with no dot on Settings; with Wi-Fi off from the start, "Couldn't check for a newer release". After the next release, this build shows the dot on Settings and Updates, and A opens the updater.
- [ ] Built-in updater, from the previous release to this one, in Gaming Mode from Steam and in Desktop Mode: Update shows progress and then Restart; Restart brings up the new version (the sidebar's version line) and Steam still shows Filepad as running. Cancel during the download leaves the old AppImage and no `.filepad-part`. Skip this version hides the dot; Stop skipping brings it back. An AppImage in a folder Filepad can't write to fails with the reason.
- [ ] Download an AppImage and a `.sh` script to Downloads: Start offers Make executable; after it, Add to Steam. In Gaming Mode and in Desktop Mode, Add to Steam puts it in the library (Proton for an `.exe` chosen in Steam), and Filepad's top bar says it asked Steam.
- [ ] Make executable on a file on an exFAT SD card or USB stick says the drive can't store file permissions.
- [ ] On a desktop without Steam, Add to Steam is never offered; with the Flatpak Steam, it adds the game.
- [ ] Run an AppImage game from Filepad, in Gaming Mode from Steam and in Desktop Mode: the first Run asks (Cancel highlighted, B does nothing), the game appears and takes the controller, and pressing buttons in the game doesn't move, open or run anything in Filepad behind it. Switching back to Filepad (Steam button in Gaming Mode, the taskbar in Desktop Mode) gives it the controller again; Filepad still responds normally at startup in Gaming Mode. Check whether Steam keeps showing Filepad as running and whether Exit game ends the started program too.
- [ ] Run a `.sh` script that asks a question (`read`) from Filepad with only the controller: it opens in the terminal without the warning, its output shows, Filepad's on-screen keyboard answers it, and Up then Enter runs it again. With a program already running in the terminal, Run says it didn't start the script.
- [ ] After Add to Steam, check whether Steam deleted `/tmp/addnonsteamgamefile`. If it stays, Filepad should remove it once Steam has taken the URL: while it exists, Steam accepts `steam://addnonsteamgame` links from anywhere.

## Scale and zoom

- [ ] Undocked, the framebuffer is 1280×800 and the 100% layout matches the previous release.
- [ ] Zoom − / 100% / + applies live, the grid reflows, and the window/framebuffer size stays fixed.
- [ ] At 200% zoom, navigate every file-menu row and open/cancel Delete: the selection, warning and controller hints remain visible, including in a small desktop window.
- [ ] Zoom survives a restart; the popup identifies the expected panel or TV.
- [ ] On a 4K TV, the floating top bar card reaches the right edge of the screen.
- [ ] Docked with Steam Game Resolution **Native**, Filepad fills a 16:9 TV on a fresh launch, without first opening the player or toggling fullscreen. The framebuffer matches the TV's resolution and text/video are sharp.
- [ ] On a desktop, a fresh launch is maximized with the taskbar/title bar available. Restore and resize it, change zoom or display DPI, and confirm it does not maximize itself again.
- [ ] Record the framebuffer resolution Steam supplies with Game Resolution **Default**.
- [ ] Docking/undocking while open re-fits the layout and restores that display's zoom; a second TV is remembered separately.
- [ ] In GNOME and KDE, drag between monitors with different scales: the scale follows the compositor and remembered zoom switches without flip-flopping.
- [ ] In an X11 desktop session, moving across monitors updates scale and remembered zoom.
- [ ] Keyboard Ctrl+/Ctrl− does not zoom; typing in the editor and terminal still works.

## Media playback, Gaming Mode

Use the release AppImage without installing mpv. After playing each file, read `~/.local/state/filepad/filepad.log` (Settings › Diagnostics › Log shows it); `hwdec-current:` records the active hardware decoder (empty or `no` means CPU). Record the AppImage version, file, resolution, decoder and result for each row. Hardware decoding is optional; CPU fallback must still play.

| Codec | File / resolution | hwdec-current | Picture and sound | Seek, pause and resume |
|---|---|---|---|---|
| H.264 | | | [ ] | [ ] |
| HEVC 8-bit | | | [ ] | [ ] |
| HEVC 10-bit | | | [ ] | [ ] |
| VP9 | | | [ ] | [ ] |
| AV1 | | | [ ] | [ ] |

- [ ] Start shows/hides the controls; Left/Right navigates all five colorful buttons and A activates the selected action.
- [ ] Up selects the seekbar; Left/Right seeks by ten seconds and repeats while held; Down returns to the buttons.
- [ ] After three idle seconds, controls disappear while playing, paused, and inside the volume menu. The Tracks picker stays visible until dismissed. A direction only reveals hidden controls; hidden A pauses and shows them.
- [ ] Use Tracks to select another audio language and subtitle language, then Subtitles off. Check separate radio groups and rows, without a divider. B hides the picker and bar while playback continues.
- [ ] Player volume changes playback loudness from 0% to 100%; A toggles mute. Device and desktop system-volume controls still work independently.
- [ ] At 200% zoom in a small window, every button is reachable and long track lists scroll to the controller selection. Long track titles scroll above the tiles so similarly named tracks can be distinguished without hovering.
- [ ] With controls visible, B hides them and preserves fullscreen; another B returns to the files. Reopen the video and restart playback after its end.
- [ ] Open an audio-only MP3/FLAC/M4A from Play; verify audible output, seek, pause/resume, EOF/replay, volume/mute, B exit and reopening. The title/status/time remain when controls hide.
- [ ] With a short idle timeout configured, first confirm dimming/screensaver/automatic sleep occurs while idle. Active audio and video prevent these actions; pausing, EOF or closing restores normal idle behavior. Repeat in desktop mode and Gaming Mode, windowed and fullscreen, on battery and plugged in. Enable Steam's **Show screensavers when playing a game** so its global suppression cannot mask a failure; see the quick test in `docs/player.md`.
- [ ] Quit or trigger a playback error while inhibition is active: no inhibition remains. A missing/rejecting portal does not prevent playback or discard a successful screensaver inhibitor.
- [ ] With hardware decoding unavailable, the same files play using the CPU.
- [ ] The terminal starts and can launch other apps; `LD_LIBRARY_PATH` has not been introduced by Filepad.
- [ ] Release assets include `Filepad-<arch>.AppImage`, `Filepad-media-sources-<arch>.tar.xz` and `Filepad-sbom-<arch>.cdx.json` for x86_64 and aarch64, plus one `Filepad-steam-artwork.zip`.

## Images, Gaming Mode

- [ ] A folder of phone photos shows thumbnails within a few seconds without the grid stuttering; reopening it shows them at once (they're cached in `~/.cache/thumbnails/normal`).
- [ ] A folder of more than 300 photos: scroll to the bottom and back to the top a few times. Thumbnails come back on the way up, the grid stays smooth, and Filepad's memory (in Desktop Mode's System Monitor) levels off instead of growing with each pass.
- [ ] A folder of videos (H.264, HEVC 10-bit, a 4K file, an MKV with subtitles) shows a frame from each with a play mark, without the grid stuttering; an audio file and a broken one keep their icons.
- [ ] A JPEG XL photo and an SVG with text open with View; the SVG's text uses a system font and stays sharp at Fit.
- [ ] A large phone photo (12 MP or more, taken in portrait) opens with View the right way up, quickly, and sharp at 100%.
- [ ] In a folder of mixed images, Left/Right (controls hidden) step through them in grid order, "First image"/"Last image" at the ends; a broken file shows its error and Right moves on.
- [ ] The right stick zooms; zoomed in, the D-pad and left stick pan and B returns to Fit, then closes the viewer with the last image selected. Rotate turns the view and resets on the next image.
- [ ] Start hides and shows the controls, and they hide themselves after three idle seconds.

## Gaming Mode, docked to a TV

- [ ] Filepad fills the TV and the text is readable.

## Desktop Mode

- [ ] Filepad opens as a normal window with KDE's title bar; maximizing the explorer keeps the desktop decorations.
- [ ] Started from Steam: the Deck's controls and an external pad both work, and the log reads `display server: X11, because Steam Input …`. Started from the application menu: the log reads `display server: Wayland`.
- [ ] Choose Fullscreen in the player controls, then Leave fullscreen; the player switches between true fullscreen and its previous window state.
- [ ] Close a fullscreen video with B, and repeat with a playback error: the explorer returns without true fullscreen and the window manager restores its previous windowed or maximized state.
- [ ] A single click opens a folder; right-click opens the item popup.
- [ ] Launched outside Steam, a Joy-Con pair works as one controller: D-pad moves, A/B/Plus act, the right stick scrolls.
