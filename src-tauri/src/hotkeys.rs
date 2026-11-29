//! The global key that opens the converter window (Ctrl+Alt+M by default). A key another program
//! already holds is reported to the window («taken by another program»).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Default)]
pub struct Hotkeys {
    registered: Mutex<Option<Shortcut>>,
    /// None = no key set; Some(false) = taken by another program.
    status: Mutex<Option<bool>>,
    /// The window is listening for a new combination: the key may not fire meanwhile.
    paused: AtomicBool,
    /// The program in front is one the key must not work in (apps.rs): let go, so it gets the keystroke.
    held_back: AtomicBool,
}

impl Hotkeys {
    pub fn status(&self) -> Option<bool> {
        self.status.lock().map(|s| *s).unwrap_or(None)
    }

    /// Registers `key` (ours is let go first).
    pub fn apply<R: Runtime>(&self, app: &AppHandle<R>, key: &str) {
        let Ok(mut registered) = self.registered.lock() else { return };
        if let Some(shortcut) = registered.take()
            && let Err(err) = app.global_shortcut().unregister(shortcut)
        {
            log::debug!("cannot unregister the key: {err}");
        }
        if self.paused.load(Ordering::SeqCst) || self.held_back.load(Ordering::SeqCst) {
            return;
        }
        let status = if key.is_empty() {
            None
        } else if let Ok(shortcut) = key.parse::<Shortcut>() {
            let result = app.global_shortcut().on_shortcut(shortcut, |app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    crate::open_main(app, Vec::new());
                }
            });
            match result {
                Ok(()) => {
                    log::info!("key {key} registered");
                    *registered = Some(shortcut);
                    Some(true)
                }
                Err(err) => {
                    log::warn!("cannot register {key}: {err} (taken by another program?)");
                    Some(false)
                }
            }
        } else {
            Some(false)
        };
        if let Ok(mut s) = self.status.lock() {
            *s = status;
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    /// While the window records a combination, the key is off (else pressing it would just open the
    /// window instead of being recorded).
    pub fn pause<R: Runtime>(&self, app: &AppHandle<R>, paused: bool, key: &str) {
        self.paused.store(paused, Ordering::SeqCst);
        self.apply(app, key);
    }

    /// A program the key must not work in came to the front (or left): the key is let go meanwhile.
    pub fn hold_back<R: Runtime>(&self, app: &AppHandle<R>, held: bool, key: &str) {
        if self.held_back.swap(held, Ordering::SeqCst) != held {
            self.apply(app, key);
        }
    }
}
