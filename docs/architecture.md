# How Filepad works

Filepad is a controller-first file browser with one window and a set of built-in apps. The most useful question when tracing an action is **which screen owns input right now?** The browser can still be visible while another screen owns the next button press.

For a first tour, follow Copy → Paste below. For build prerequisites, see [Building](../README.md#building).

## From startup to a frame

[main.rs](../src/main.rs) prepares the platform and starts eframe with a maximized window. [Filepad::new](../src/app.rs) loads settings, starts the gamepad reader and native services, and uses `Filepad::with` to build the initial state and request Home. The [whole-app tests](../src/app/tests.rs) use that same constructor with a temporary home and a channel for button events, so they never start the real gamepad reader.

In the `eframe::App` implementation, start with two methods.

- **`ui`** collects controller input and applies it, then draws the active screen; pointer actions arrive through widget responses while drawing. At the end, `poll_jobs` takes whatever background work finished (a file operation, the update, the Name app's create or rename, the editor's open or save, the item popup's worker card), so a press made this frame is handled by the screen it was meant for, never by the screen that replaces it. The item popup's card returns a [`working::Done`](../src/app/working.rs), one enum naming every effect its work can have, and `apply_done` applies it after the card has closed.
- **`logic`** applies zoom, finished folder listings and folder changes, drive and player events and the terminal's exit, and checks whether the window may close. It only polls file operations and the update itself when no frame is being drawn (a minimized or covered window) or a close was asked. It knows a frame is being drawn from a mark that egui's begin-pass hook leaves for the root window ([`root_pass`](../src/app/root_pass.rs)), which `logic` takes; eframe 0.37 runs that hook before `logic` and `ui` in a drawn pass and skips it in a logic-only one. Check that order again when egui is upgraded.

`Filepad::screen` is one value: `Screen::Browser(Overlay)`, with at most one popup or worker card, or `Screen::App(Session)`, one built-in app. The browser keeps its location and selection while an app is open.

## Where decisions live

| Question | Start here |
| --- | --- |
| Which action did the user request? | [input](../src/input.rs) maps buttons and repeats. [app/input.rs](../src/app/input.rs) decides which screen handles it; on the grid, a press and a click both become a `GridAction` and `grid_takes` decides whether the grid takes it. |
| What is shown, and what is it waiting for? | [Browser](../src/app/browser.rs) owns the folder on screen, its entries and the one pending listing, and decides Back, refreshes and recovery, with tests that need no window. |
| Is this a file, an action tile or a way to go up? | [Browser tiles](../src/app/actions.rs) combine entries and actions. A grid index can differ from an entry index: use `entry_at` and `tile_of_entry`. |
| What can change on disk? | [files](../src/files.rs) owns transfer, archive and filesystem rules. [platform](../src/platform.rs) supplies OS-specific behaviour. |
| How is it drawn? | [ui](../src/ui.rs) provides shared widgets and layout. [embedded](../src/embedded.rs) defines the built-in apps and what each one answers (its controls, Back, whether it types, whether a quit may go ahead, whether it keeps the device awake). |
| How does background work report back? | [worker](../src/worker.rs): a `Job` thread with a Stop request, progress and one result, and `SHOW_AFTER`, the 150 ms before any spinner or card appears. |
| Where does an update go? | [Update handling](../src/app/updates.rs) presents the offer. The [Updater](../src/embedded/updater.rs) runs [the installer](../src/update/install.rs) as its own job, which verifies the download and replaces the AppImage. |

## Follow Copy → Paste

| Step | Where to look | What changes |
| --- | --- | --- |
| Open the item menu | [Mapper](../src/input.rs), [input routing](../src/app/input.rs), [grid clicks](../src/app/view.rs) | Start on an entry, A on a file or a right-click reaches `open_popup` in [popups.rs](../src/app/popups.rs). In select mode A ticks instead. |
| Choose Copy | [ItemAction](../src/app/item_menu.rs), [popup handlers](../src/app/popups.rs) | `run` records the source folder and the chosen entries in [Staged](../src/app/staging.rs). No bytes move yet. |
| Choose a destination | [Action::Clipboard](../src/app/actions.rs), [paste](../src/app/popups.rs) | The clipboard tile opens the conflict choices. Confirming builds an `Operation` from the staged paths (`Staged::paste`) and starts it. |
| Perform the copy | [start](../src/app/apps.rs), [Mover](../src/embedded/mover.rs), [Task](../src/files/operation/task.rs), [Operation](../src/files/operation.rs) | The Mover opens at once but shows only after 150 ms. Its worker first runs the checks in `operation.rs` (same folder, into itself, a taken name), then the transfer through [filesystem operations](../src/files/ops.rs), sending progress, each item's state and the result. |
| Return to the grid | `poll_mover` in [app.rs](../src/app.rs), [close_app](../src/app/apps.rs) | Success or a refusal closes the Mover, shows the result in the top bar and reloads the folder once, keeping the selection. A failure or a cancel stays on the Mover until closed. |

**Why one foreground operation?** It gives progress, cancellation and password prompts a single owner, and nothing has to stop the browser from touching what an operation is using. The worker runs on its own thread so the UI keeps drawing. Because the Mover is already the screen during its first 150 ms, the grid stays visible but takes no input, so a quick operation never flashes a screen and a press can't reach the old folder.

Try the whole flow from the repository root with `cargo test --locked --all-features copy_and_paste_through_the_popup_and_the_clipboard_tile`. The [Mover tests](../src/app/tests/mover.rs) cover the quick, cancelled and failed paths.

## When a folder looks stale

Start in `send_listing`, `poll_listing` and `apply_listing` in [app.rs](../src/app.rs), and the [Browser](../src/app/browser.rs) that decides what each result means. The folder shown, the pending request and the watched folder can all point to different places.

1. **Opening and refreshing have different input rules.** While a folder opens, the old grid takes nothing but a move to the sidebar (`Browser::allows`), even before the spinner appears, and Back goes up from the folder being opened. A refresh keeps the cursor and focus as they are when its listing arrives.
2. **Watch before listing.** The [lister](../src/files/listing.rs) moves the [watch](../src/files/watch.rs) to a folder on its worker thread right before reading it, so a file added while the folder is read, or before the listing is shown, triggers another refresh. Only the newest request's result is taken.
3. **Recover the view that remains on screen.** If opening B fails, changes in A may have been missed while the watch was on B. The browser lists A again, which moves the watch back. A failed refresh of a folder that's gone climbs to the nearest folder left, once; a failed climb only reports.
4. **A path can name a replacement folder.** The watch remembers the folder's device and inode and is set up again when the path now names another folder, or when the kernel dropped the watch, even if a new folder reuses the inode. The [Linux watcher](../src/platform/watch/linux.rs) keeps watching a renamed folder until the replacement is watched.

Run `cargo test --locked --all-features a_change_after_the_folder_is_read_but_before_it_shows_still_shows` and `a_change_while_the_watch_is_still_elsewhere_shows_in_the_listing` to see the ordering guarantees exercised. For a mount that completes after the user moves on, follow the pending mount in [storage handling](../src/app/storage.rs) and the [removable storage guide](storage.md).

## What survives closing a screen?

| Resource | Lifetime and reason |
| --- | --- |
| Terminal | The [shell session](../src/embedded/terminal.rs) belongs to Filepad. Hide keeps it running; Exit, or the shell exiting, ends it. Leaving the terminal moves the browser to the shell's folder. |
| Player | [Closing the player](../src/app/apps.rs) finishes saving the volume, leaves fullscreen and releases the video surface. See [player behaviour](player.md). |
| Editor | Unsaved changes need an answer on both closing the editor and quitting the window: one close request (`editor::Closing`) remembers which, and `guard_quit` in [app.rs](../src/app.rs) asks the app through `EmbeddedApp::quit`. A failed save keeps the text. A save first checks the file is still what the editor last read or wrote, so a change another program made is never overwritten silently: the editor asks Cancel, Reload or Overwrite (`editor::Error::Changed`). |
| On-screen keyboard | [Visibility](../src/app/keyboard.rs) is a saved global preference. Key focus and modifiers reset on hide. A password field and the terminal offer fewer edit actions. |
| Suspend inhibition | A running file operation or update keeps the device from sleeping, asked of the app on screen each frame (`EmbeddedApp::holds_suspend`). A failure screen can stay after the hold ends. Playback has its [own rules](player.md#dimming-and-sleep). |

## Where to make a change

- **Add a file action.** Start with [entry metadata](../src/files/entries.rs), which records what each entry is, and [Facts](../src/files/facts.rs). Add the action, order, icon and rule to [item_menu.rs](../src/app/item_menu.rs); if it opens or changes a file's contents, list it in `needs_regular`. Route it in [popups.rs](../src/app/popups.rs). Enable all can run an action whose rule said no, so check again when it runs. Test the rule and the final filesystem result separately.
- **Add a setting.** Add its default, validation and TOML form to [preferences.rs](../src/settings/preferences.rs), with a getter and a saving setter on `Settings` in [settings.rs](../src/settings.rs). Its [tests](../src/settings/preferences/tests.rs) run in memory; the [disk tests](../src/settings/tests.rs) cover saving. Use the [scaling guide](scaling.md) for per-display preferences.
- **Add an embedded app.** Start with [EmbeddedApp](../src/embedded.rs) and give the app its own `Control` enum and outcome. Follow [session setup, input, rendering and close](../src/app/apps.rs), then decide whether it types, whether it may be quit, what stays alive when hidden and which entry gets focus on return.
- **Change native behaviour.** Start at [platform](../src/platform.rs). Linux is the shipped target; Windows is checked for compilation and lints. For new OS or network access, update [SECURITY.md](../SECURITY.md), which its [inventory test](../src/tests.rs) checks.

## How to verify a change

Test a rule beside its owner. Use temporary folders for real writes and the [app harness](../src/app/tests.rs) for focus, popups and controller sequences. Its scenarios are grouped by feature under [app/tests/](../src/app/tests) (navigation, editing, keyboard, the Name app, launching, updates, the player, the item popup, the Mover, layout, the sidebar, storage, Trash and the viewer), so `cargo test --locked --all-features app::tests::editing` runs one group. The [UDisks tests](../src/platform/storage/udisks/tests.rs) run a real client against a private test service. Packaged behaviour and hardware checks are covered in [checks and releases](ci.md), [media runtime](media-runtime.md) and the [release checklist](release-checklist.md).

Keep design rationale in tracked Markdown. The source-comment restriction still applies, including Rust doc comments; required safety explanations stay. Update this guide when a responsibility or ordering rule changes.
