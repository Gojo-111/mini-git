use crate::refs;
use crate::repo::Repo;
use crate::{Output, Result, YELLOW};

pub fn run(repo: &Repo, oneline: bool, start: Option<&str>, out: &mut Output) -> Result<()> {
    let first = match start {
        Some(name) => Some(refs::resolve(repo, name)?),
        None => refs::head_commit(repo)?,
    };
    let Some(mut id) = first else {
        writeln!(out.out, "no commits yet")?;
        return Ok(());
    };

    // No merges, so history is a straight line back through the parents.
    let store = repo.store();
    let mut first = true;
    loop {
        let c = store.read_commit(&id)?;
        if oneline {
            writeln!(
                out.out,
                "{} {}",
                out.paint(YELLOW, &id.short()),
                c.summary()
            )?;
        } else {
            if !first {
                writeln!(out.out)?;
            }
            writeln!(out.out, "{}", out.paint(YELLOW, &format!("commit {id}")))?;
            writeln!(out.out, "Author: {} <{}>", c.author.name, c.author.email)?;
            writeln!(
                out.out,
                "Date:   {} {}",
                format_date(c.author.time),
                c.author.tz
            )?;
            writeln!(out.out)?;
            for line in c.message.trim_end().lines() {
                writeln!(out.out, "    {line}")?;
            }
        }
        first = false;
        match c.parent {
            Some(p) => id = p,
            None => break,
        }
    }
    Ok(())
}

/// A Unix timestamp as `Tue Oct 21 12:22:00 2025`, in UTC, the way Git prints it.
pub fn format_date(ts: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];

    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{} {} {} {:02}:{:02}:{:02} {}",
        // 1970-01-01 was a Thursday.
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(m - 1) as usize],
        d,
        secs / 3600,
        secs % 3600 / 60,
        secs % 60,
        y
    )
}

/// Days since 1970-01-01 to (year, month, day). Howard Hinnant's algorithm:
/// count in 400-year eras starting on March 1st, so the leap day falls last.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates() {
        assert_eq!(format_date(0), "Thu Jan 1 00:00:00 1970");
        assert_eq!(format_date(951_782_400), "Tue Feb 29 00:00:00 2000");
        assert_eq!(format_date(1_761_049_320), "Tue Oct 21 12:22:00 2025");
        assert_eq!(format_date(1_234_567_890), "Fri Feb 13 23:31:30 2009");
        assert_eq!(format_date(4_102_444_799), "Thu Dec 31 23:59:59 2099");
        assert_eq!(format_date(-1), "Wed Dec 31 23:59:59 1969");
    }
}
