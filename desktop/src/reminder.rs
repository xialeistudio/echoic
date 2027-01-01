//! A daily notification that also arrives when the app is closed.
//!
//! The system keeps the next two weeks of reminders. Every start of the app fills them up again,
//! and reaching the goal takes today's away.

/// Only macOS can deliver a notification for an app that is not running without a helper program.
pub const AVAILABLE: bool = cfg!(target_os = "macos");

/// The half hours a reminder can be set to, such as "20:00".
pub fn times() -> Vec<String> {
    (12..48)
        .map(|half| format!("{:02}:{:02}", half / 2, half % 2 * 30))
        .collect()
}

/// "20:30" as hour and minute.
pub fn clock(time: &str) -> Option<(u32, u32)> {
    let (hour, minute) = time.split_once(':')?;
    let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

#[cfg(target_os = "macos")]
mod system {
    use std::{ptr::NonNull, sync::mpsc, time::Duration};

    use block2::RcBlock;
    use chrono::{Datelike, Days, Local, NaiveTime};
    use objc2::runtime::Bool;
    use objc2_foundation::{NSArray, NSBundle, NSDateComponents, NSError, NSString};
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNCalendarNotificationTrigger, UNMutableNotificationContent,
        UNNotificationRequest, UNUserNotificationCenter,
    };

    const DAYS: u64 = 14;

    /// Outside an app bundle macOS ends a program that asks for this.
    fn center() -> Option<objc2::rc::Retained<UNUserNotificationCenter>> {
        NSBundle::mainBundle().bundleIdentifier()?;
        Some(UNUserNotificationCenter::currentNotificationCenter())
    }

    /// Ask the user once whether notifications are welcome. Blocks until there is an answer.
    pub fn allow() -> bool {
        let Some(center) = center() else {
            return false;
        };
        let (answer, wait) = mpsc::channel();
        let done = RcBlock::new(move |yes: Bool, _: *mut NSError| {
            let _ = answer.send(yes.as_bool());
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
            &done,
        );
        wait.recv_timeout(Duration::from_secs(600)).unwrap_or(false)
    }

    /// Replace every waiting reminder. `None` leaves none.
    pub fn schedule(at: Option<(u32, u32)>, skip_today: bool, title: &str, body: &str) {
        let Some(center) = center() else { return };
        let now = Local::now().naive_local();
        let days = (0..DAYS).map(|n| now.date() + Days::new(n));
        let name = |n: u64| NSString::from_str(&format!("practice-{n}"));
        let names: Vec<_> = (0..DAYS).map(name).collect();
        let names = NSArray::from_retained_slice(&names);
        center.removePendingNotificationRequestsWithIdentifiers(&names);
        center.removeDeliveredNotificationsWithIdentifiers(&names);
        let Some((hour, minute)) = at else { return };
        let Some(time) = NaiveTime::from_hms_opt(hour, minute, 0) else {
            return;
        };
        for (n, day) in days.enumerate() {
            if n == 0 && (skip_today || time <= now.time()) {
                continue;
            }
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(title));
            content.setBody(&NSString::from_str(body));
            let when = NSDateComponents::new();
            when.setYear(day.year() as isize);
            when.setMonth(day.month() as isize);
            when.setDay(day.day() as isize);
            when.setHour(hour as isize);
            when.setMinute(minute as isize);
            let trigger = UNCalendarNotificationTrigger::triggerWithDateMatchingComponents_repeats(
                &when, false,
            );
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &name(n as u64),
                &content,
                Some(&trigger),
            );
            let failed = RcBlock::new(|error: *mut NSError| {
                if let Some(error) = NonNull::new(error) {
                    // SAFETY: the system passes a valid error for the length of this call.
                    let error = unsafe { error.as_ref() };
                    eprintln!("reminder: {}", error.localizedDescription());
                }
            });
            center.addNotificationRequest_withCompletionHandler(&request, Some(&failed));
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod system {
    pub fn allow() -> bool {
        false
    }

    pub fn schedule(_: Option<(u32, u32)>, _: bool, _: &str, _: &str) {}
}

pub use system::{allow, schedule};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_back() {
        let times = times();
        assert_eq!(times.first().map(String::as_str), Some("06:00"));
        assert_eq!(times.last().map(String::as_str), Some("23:30"));
        assert!(times.iter().all(|t| clock(t).is_some()));
        assert_eq!(clock("20:30"), Some((20, 30)));
        assert_eq!(clock("25:00"), None);
        assert_eq!(clock("x"), None);
    }
}
