// Prevent console window in addition to Slint window in Windows release builds when, e.g., starting the app via file manager. Ignored on other platforms.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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



use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct MatchTimers {
    last_update: Instant,
    match_remaining: Duration,
    match_running: bool,
    white_oseikomi_elapsed: Duration,
    white_oseikomi_running: bool,
    blue_oseikomi_elapsed: Duration,
    blue_oseikomi_running: bool,
}

impl MatchTimers {
    fn new(match_time_min: i32) -> Self {
        Self {
            last_update: Instant::now(),
            match_remaining: Duration::from_secs(match_time_min.max(0) as u64 * 60),
            match_running: false,
            white_oseikomi_elapsed: Duration::ZERO,
            white_oseikomi_running: false,
            blue_oseikomi_elapsed: Duration::ZERO,
            blue_oseikomi_running: false,
        }
    }

    fn advance(&mut self, now: Instant, oseikomi_limit: Duration) {
        let elapsed = now.duration_since(self.last_update);
        self.last_update = now;

        if self.match_running {
            self.match_remaining = self.match_remaining.saturating_sub(elapsed);
            if self.match_remaining.is_zero() {
                self.match_running = false;
            }
        }

        advance_oseikomi(
            &mut self.white_oseikomi_elapsed,
            &mut self.white_oseikomi_running,
            elapsed,
            oseikomi_limit,
        );
        advance_oseikomi(
            &mut self.blue_oseikomi_elapsed,
            &mut self.blue_oseikomi_running,
            elapsed,
            oseikomi_limit,
        );
    }
}

fn advance_oseikomi(elapsed: &mut Duration, running: &mut bool, delta: Duration, limit: Duration) {
    if *running {
        *elapsed = elapsed.saturating_add(delta).min(limit);
        if *elapsed >= limit {
            *running = false;
        }
    }
}

fn format_countdown(remaining: Duration) -> String {
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

fn update_ui(ui: &JudoScoreboard, timers: &MatchTimers) {
    ui.set_countdown_text(format_countdown(timers.match_remaining).into());
    ui.set_match_timer_running(timers.match_running);
    ui.set_oseikomi_white(timers.white_oseikomi_elapsed.as_secs() as i32);
    ui.set_oseikomi_white_running(timers.white_oseikomi_running);
    ui.set_oseikomi_blue(timers.blue_oseikomi_elapsed.as_secs() as i32);
    ui.set_oseikomi_blue_running(timers.blue_oseikomi_running);
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = JudoScoreboard::new()?;
    let ui_weak = ui.as_weak();
    slint::invoke_from_event_loop(move || ui_weak.unwrap().window().set_maximized(true)).unwrap();


    let timers = Rc::new(RefCell::new(MatchTimers::new(ui.get_match_time_min())));
    update_ui(&ui, &timers.borrow());

    let ui_weak = ui.as_weak();
    let timer_state = Rc::clone(&timers);
    ui.on_match_timer_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
                );
                if !timers.match_remaining.is_zero() {
                    timers.match_running = !timers.match_running;
                }
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_match_timer_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
                );
                timers.match_remaining =
                    Duration::from_secs(ui.get_match_time_min().max(0) as u64 * 60);
                timers.match_running = false;
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_save_config({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
                );
                timers.match_remaining =
                    Duration::from_secs(ui.get_match_time_min().max(0) as u64 * 60);
                timers.match_running = false;
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_oseikomi_white_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                let limit = Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64);
                timers.advance(Instant::now(), limit);
                if timers.white_oseikomi_elapsed < limit {
                    timers.white_oseikomi_running = !timers.white_oseikomi_running;
                }
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_oseikomi_white_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
                );
                timers.white_oseikomi_elapsed = Duration::ZERO;
                timers.white_oseikomi_running = false;
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_oseikomi_blue_toggle({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                let limit = Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64);
                timers.advance(Instant::now(), limit);
                if timers.blue_oseikomi_elapsed < limit {
                    timers.blue_oseikomi_running = !timers.blue_oseikomi_running;
                }
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    ui.on_oseikomi_blue_reset({
        let ui_weak = ui_weak.clone();
        move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut timers = timer_state.borrow_mut();
                timers.advance(
                    Instant::now(),
                    Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
                );
                timers.blue_oseikomi_elapsed = Duration::ZERO;
                timers.blue_oseikomi_running = false;
                update_ui(&ui, &timers);
            }
        }
    });

    let timer_state = Rc::clone(&timers);
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(100),
        move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let mut timers = timer_state.borrow_mut();
            timers.advance(
                Instant::now(),
                Duration::from_secs(ui.get_oseikomi_limit_sec().max(0) as u64),
            );
            update_ui(&ui, &timers);
        },
    );

    ui.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn match_countdown_stops_at_zero() {
        let start = Instant::now();
        let mut timers = MatchTimers::new(1);
        timers.last_update = start;
        timers.match_running = true;

        timers.advance(start + Duration::from_secs(61), Duration::from_secs(20));

        assert!(timers.match_remaining.is_zero());
        assert!(!timers.match_running);
    }

    #[test]
    fn fighter_oseikomi_timers_run_independently_and_respect_limit() {
        let start = Instant::now();
        let mut timers = MatchTimers::new(2);
        timers.last_update = start;
        timers.white_oseikomi_running = true;

        timers.advance(start + Duration::from_secs(25), Duration::from_secs(20));

        assert_eq!(timers.white_oseikomi_elapsed, Duration::from_secs(20));
        assert!(!timers.white_oseikomi_running);
        assert_eq!(timers.blue_oseikomi_elapsed, Duration::ZERO);
        assert!(!timers.blue_oseikomi_running);
    }

    #[test]
    fn countdown_rounds_up_until_the_last_fractional_second() {
        assert_eq!(format_countdown(Duration::from_millis(1001)), "00:02");
        assert_eq!(format_countdown(Duration::ZERO), "00:00");
    }
}
