// Prevent console window in addition to Slint window in Windows release builds when, e.g., starting the app via file manager. Ignored on other platforms.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::error::Error;

slint::include_modules!();

// fn main() -> Result<(), Box<dyn Error>> {
//     let ui = AppWindow::new()?;

    // let ui_handle = ui.as_weak();
    // ui.on_request_increase_value(move || {
    //     let ui = ui_handle.unwrap();
    //     ui.set_counter(ui.get_counter() + 1);
    // });

//     ui.run()?;

//     Ok(())
// }


// fn main() -> Result<(), Box<dyn Error>> {

//     let ui = JudoScoreboard::new()?;
    
//     ui.run()?;
//     Ok(())
// }



use std::sync::mpsc;
use std::thread;
use std::time::Duration;

enum AppEvent {
    TickSecond,
    SaveRequested,
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = JudoScoreboard::new()?;
    let (tx, rx) = mpsc::channel::<AppEvent>();

    // ui.on_scores_changed(|value| {
    //     println!("Score geändert: {value}");
    // });

    // Optionaler Hintergrund-Thread (z. B. für Countdown / Oseikomi-Timer)
    let timer_tx = tx.clone();
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            if timer_tx.send(AppEvent::TickSecond).is_err() {
                break;
            }
        }
    });

    // 1. Callback direkt aus der UI verarbeiten
    // {
    //     let ui_weak = ui.as_weak();
    //     ui.on_toggle_fullscreen(move || {
    //         if let Some(ui) = ui_weak.upgrade() {
    //             let next = !ui.get_is_fullscreen();
    //             ui.set_is_fullscreen(next);
    //         }
    //     });
    // }

    // 2. Callback in einen Channel leiten (nützlich für zentrale State-/Datei-/Timer-Logik)
    // {
    //     let event_tx = tx.clone();
    //     ui.on_save_config(move || {
    //         let _ = event_tx.send(AppEvent::SaveRequested);
    //     });
    // }

    // 3. Events aus dem Channel auf dem UI-Thread verarbeiten
    let ui_weak = ui.as_weak();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(50),
        move || {
            while let Ok(ev) = rx.try_recv() {
                let Some(ui) = ui_weak.upgrade() else {
                    return;
                };
                match ev {
                    AppEvent::TickSecond => {
                        // Hier Countdown / Oseikomi aktualisieren
                        let _ = ui.get_countdown_text();
                    }
                    AppEvent::SaveRequested => {
                        // Konfiguration speichern
                        let _ = ui.get_max_points();
                    }
                }
            }
        },
    );

    ui.run()
}