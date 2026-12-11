use std::time::Duration;

#[cfg(target_os = "macos")]
pub fn promote_current_thread_interactive() -> Result<(), String> {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative_priority: i32) -> i32;
    }
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    let rc = unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("pthread_set_qos_class_self_np returned {rc}"))
    }
}

#[cfg(not(target_os = "macos"))]
pub fn promote_current_thread_interactive() -> Result<(), String> {
    Ok(())
}

pub fn promote_audio_thread(period: Duration) -> Result<(), String> {
    promote_current_thread_interactive()?;
    promote_time_critical(period)
}

#[cfg(target_os = "macos")]
fn promote_time_critical(period: Duration) -> Result<(), String> {
    #[repr(C)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }
    #[repr(C)]
    struct TimeConstraint {
        period: u32,
        computation: u32,
        constraint: u32,
        preemptible: u32,
    }
    unsafe extern "C" {
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn mach_thread_self() -> u32;
        fn thread_policy_set(
            thread: u32,
            flavor: u32,
            policy: *mut TimeConstraint,
            count: u32,
        ) -> i32;
    }
    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    unsafe {
        let mut tb = Timebase { numer: 0, denom: 0 };
        if mach_timebase_info(&mut tb) != 0 || tb.numer == 0 || tb.denom == 0 {
            return Err("mach_timebase_info failed".into());
        }
        let ns = period.as_nanos().max(1) as u64;
        let ticks = ns.saturating_mul(tb.denom as u64) / tb.numer as u64;
        let period_ticks = ticks.clamp(1, u32::MAX as u64) as u32;
        let mut policy = TimeConstraint {
            period: period_ticks,
            computation: (period_ticks / 2).max(1),
            constraint: period_ticks,
            preemptible: 1,
        };
        let rc = thread_policy_set(
            mach_thread_self(),
            THREAD_TIME_CONSTRAINT_POLICY,
            &mut policy,
            4,
        );
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("thread_policy_set returned {rc}"))
        }
    }
}

#[cfg(target_os = "linux")]
fn promote_time_critical(_period: Duration) -> Result<(), String> {
    #[repr(C)]
    struct SchedParam {
        priority: i32,
    }
    unsafe extern "C" {
        fn sched_setscheduler(pid: i32, policy: i32, param: *const SchedParam) -> i32;
    }
    const SCHED_FIFO: i32 = 1;
    let rc = unsafe {
        let param = SchedParam { priority: 1 };
        sched_setscheduler(0, SCHED_FIFO, &param)
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("sched_setscheduler returned {rc}"))
    }
}

#[cfg(target_os = "windows")]
fn promote_time_critical(_period: Duration) -> Result<(), String> {
    unsafe extern "system" {
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(thread: isize, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_TIME_CRITICAL: i32 = 15;
    let rc = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
    if rc == 0 {
        Err("SetThreadPriority failed".into())
    } else {
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
fn promote_time_critical(_period: Duration) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn promoting_the_audio_thread_reports_its_result() {
        let result = promote_audio_thread(Duration::from_millis(3));
        assert!(result.is_ok(), "{result:?}");
    }
}
