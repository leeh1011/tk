//! 리마인더 시간 입력 파싱.
//!
//! 입력 맨 앞의 시간 표현을 읽고, 나머지를 리마인더 내용으로 돌려준다.
//! 현재 시각(`now`)을 인자로 받기 때문에 실제 시간을 기다리지 않고 테스트할 수 있고,
//! 시간대(CLI는 컴퓨터의 로컬, 봇은 설정한 시간대)도 `now`의 시간대를 그대로 따른다.
//!
//! 지원하는 형식:
//!
//! | 종류 | 예 |
//! |---|---|
//! | 상대 시간 | `30분 뒤`, `2시간 후`, `3일뒤`, `90m`, `2h`, `1d` |
//! | 날짜 단어 + 시각 | `오늘 18:00`, `내일 09:00`, `모레 오후 3시`, `내일 9시 30분` |
//! | 시각만 | `21:30`, `오후 9시` (지났으면 다음 날) |
//! | 날짜 + 시각 | `2026-12-31 23:00` |

use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveTime, TimeZone, Timelike, Utc,
};

use crate::error::{Error, Result};

/// 형식을 모를 때 보여줄 안내.
pub const TIME_HELP: &str =
    "예: \"30분 뒤\", \"2시간 후\", \"내일 09:00\", \"오늘 오후 3시\", \"21:30\", \"2026-12-31 23:00\"";

/// `input` 앞부분의 시간 표현을 해석해서 (알림 시각, 나머지 내용)을 돌려준다.
///
/// - 알림 시각은 UTC이고 초 단위 이하는 버린다.
/// - 내용이 비어 있으면 [`Error::EmptyReminder`].
/// - 이미 지난 시각이면 [`Error::InvalidTime`].
pub fn parse_when<Tz: TimeZone>(
    input: &str,
    now: &DateTime<Tz>,
) -> Result<(DateTime<Utc>, String)> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    if tokens.is_empty() {
        return Err(invalid("시간과 내용을 입력해 주세요"));
    }

    let (at, used) = parse_prefix(&tokens, now)?;
    let at = truncate_to_second(at);
    let body = tokens[used..].join(" ");

    if body.is_empty() {
        return Err(Error::EmptyReminder);
    }
    if at <= now.with_timezone(&Utc) {
        return Err(invalid("이미 지난 시각이에요"));
    }
    Ok((at, body))
}

/// UTC 시각을 `tz` 시간대로 바꿔 `2026-12-24(목) 09:00` 형식으로 만든다.
pub fn display<Tz: TimeZone>(t: DateTime<Utc>, tz: &Tz) -> String
where
    Tz::Offset: std::fmt::Display,
{
    let local = t.with_timezone(tz);
    let weekday =
        ["월", "화", "수", "목", "금", "토", "일"][local.weekday().num_days_from_monday() as usize];
    format!(
        "{}({weekday}) {}",
        local.format("%Y-%m-%d"),
        local.format("%H:%M")
    )
}

/// 초 단위 이하를 버린다. DB에 저장되는 문자열 형식을 일정하게 맞추기 위해 쓴다.
pub fn truncate_to_second(t: DateTime<Utc>) -> DateTime<Utc> {
    t.with_nanosecond(0).unwrap_or(t)
}

fn invalid(msg: &str) -> Error {
    Error::InvalidTime(format!("{msg}. {TIME_HELP}"))
}

/// 시간 표현을 읽고 (UTC 시각, 사용한 토큰 수)를 돌려준다.
fn parse_prefix<Tz: TimeZone>(t: &[&str], now: &DateTime<Tz>) -> Result<(DateTime<Utc>, usize)> {
    if let Some((dur, used)) = parse_relative(t) {
        return Ok((now.with_timezone(&Utc) + dur, used));
    }

    let today = now.date_naive();
    let (date, mut used, explicit_day) = match t[0] {
        "오늘" => (today, 1, true),
        "내일" => (today + Duration::days(1), 1, true),
        "모레" => (today + Duration::days(2), 1, true),
        s => match NaiveDate::parse_from_str(s, "%Y-%m-%d") {
            Ok(d) => (d, 1, true),
            Err(_) => (today, 0, false),
        },
    };

    let (time, clock_used) =
        parse_clock(&t[used..]).ok_or_else(|| invalid("시간 형식을 찾지 못했어요"))?;
    used += clock_used;

    let mut at = to_utc(&now.timezone(), date.and_time(time))?;
    // 날짜 없이 시각만 쓴 경우, 이미 지났으면 다음 날로 본다.
    if !explicit_day && at <= now.with_timezone(&Utc) {
        at = to_utc(&now.timezone(), (date + Duration::days(1)).and_time(time))?;
    }
    Ok((at, used))
}

fn to_utc<Tz: TimeZone>(tz: &Tz, local: chrono::NaiveDateTime) -> Result<DateTime<Utc>> {
    match tz.from_local_datetime(&local) {
        LocalResult::Single(t) => Ok(t.with_timezone(&Utc)),
        LocalResult::Ambiguous(earlier, _) => Ok(earlier.with_timezone(&Utc)),
        LocalResult::None => Err(invalid("그 시간대에는 없는 시각이에요")),
    }
}

/// `30분 뒤`, `30분뒤`, `2시간 후`, `90m` 같은 상대 시간.
fn parse_relative(t: &[&str]) -> Option<(Duration, usize)> {
    let first = t[0];
    let (core, has_suffix) = match first
        .strip_suffix('뒤')
        .or_else(|| first.strip_suffix('후'))
    {
        Some(rest) => (rest, true),
        None => (first, false),
    };

    let digits_end = core.find(|c: char| !c.is_ascii_digit())?;
    if digits_end == 0 {
        return None;
    }
    let n: i64 = core[..digits_end].parse().ok()?;
    if n <= 0 {
        return None;
    }
    let dur = match &core[digits_end..] {
        "분" | "m" | "min" => Duration::minutes(n),
        "시간" | "h" => Duration::hours(n),
        "일" | "d" => Duration::days(n),
        _ => return None,
    };

    let used = if !has_suffix && matches!(t.get(1), Some(&"뒤") | Some(&"후")) {
        2
    } else {
        1
    };
    Some((dur, used))
}

/// `09:00`, `9시`, `9시30분`, `9시 30분`, `9시반`, 앞에 `오전`/`오후`가 붙을 수 있다.
fn parse_clock(t: &[&str]) -> Option<(NaiveTime, usize)> {
    let (pm, mut used) = match *t.first()? {
        "오전" => (Some(false), 1),
        "오후" => (Some(true), 1),
        _ => (None, 0),
    };
    let tok = t.get(used)?;
    used += 1;

    let mut hour: u32;
    let minute: u32;
    if let Some((h, m)) = tok.split_once(':') {
        hour = h.parse().ok()?;
        minute = m.parse().ok()?;
    } else if let Some((h, rest)) = tok.split_once('시') {
        hour = h.parse().ok()?;
        minute = match rest {
            "" => match t.get(used).and_then(|s| s.strip_suffix('분')) {
                Some(m) => {
                    used += 1;
                    m.parse().ok()?
                }
                None => 0,
            },
            "반" => 30,
            r => r.strip_suffix('분')?.parse().ok()?,
        };
    } else {
        return None;
    }

    match pm {
        Some(true) if hour < 12 => hour += 12,
        Some(false) if hour == 12 => hour = 0,
        Some(_) if hour > 12 => return None,
        _ => {}
    }
    // 범위를 벗어난 값(25시, 70분)은 from_hms_opt가 None을 돌려준다.
    NaiveTime::from_hms_opt(hour, minute, 0).map(|time| (time, used))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono_tz::Asia::Seoul;

    /// 2026-12-23 14:20:30 (서울)
    fn now() -> DateTime<chrono_tz::Tz> {
        Seoul.with_ymd_and_hms(2026, 12, 23, 14, 20, 30).unwrap()
    }

    fn seoul(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        Seoul
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn parse(s: &str) -> (DateTime<Utc>, String) {
        parse_when(s, &now()).unwrap()
    }

    #[test]
    fn relative_minutes_with_space() {
        let (at, body) = parse("30분 뒤 약 먹기");
        assert_eq!(at, seoul(2026, 12, 23, 14, 50) + Duration::seconds(30));
        assert_eq!(body, "약 먹기");
    }

    #[test]
    fn relative_attached_suffix_and_hours() {
        let (at, body) = parse("2시간후 회의");
        assert_eq!(at, seoul(2026, 12, 23, 16, 20) + Duration::seconds(30));
        assert_eq!(body, "회의");
    }

    #[test]
    fn relative_english_units() {
        assert_eq!(
            parse("90m 빨래").0,
            now().with_timezone(&Utc) + Duration::minutes(90)
        );
        assert_eq!(
            parse("1d 택배").0,
            now().with_timezone(&Utc) + Duration::days(1)
        );
    }

    #[test]
    fn tomorrow_with_clock() {
        let (at, body) = parse("내일 09:00 회의 준비");
        assert_eq!(at, seoul(2026, 12, 24, 9, 0));
        assert_eq!(body, "회의 준비");
    }

    #[test]
    fn korean_clock_forms() {
        assert_eq!(parse("모레 오후 3시 병원").0, seoul(2026, 12, 25, 15, 0));
        assert_eq!(parse("내일 9시 30분 운동").0, seoul(2026, 12, 24, 9, 30));
        assert_eq!(parse("내일 9시반 운동").0, seoul(2026, 12, 24, 9, 30));
        assert_eq!(parse("내일 오전 12시 자정").0, seoul(2026, 12, 24, 0, 0));
    }

    #[test]
    fn bare_clock_today_or_tomorrow() {
        assert_eq!(parse("21:30 일기").0, seoul(2026, 12, 23, 21, 30));
        // 08:00은 이미 지났으므로 다음 날
        assert_eq!(parse("08:00 기상").0, seoul(2026, 12, 24, 8, 0));
    }

    #[test]
    fn absolute_date() {
        let (at, body) = parse("2026-12-31 23:00 한 해 정리");
        assert_eq!(at, seoul(2026, 12, 31, 23, 0));
        assert_eq!(body, "한 해 정리");
    }

    #[test]
    fn past_time_with_explicit_day_is_rejected() {
        let r = parse_when("오늘 09:00 지난 일", &now());
        assert!(matches!(r, Err(Error::InvalidTime(_))));
    }

    #[test]
    fn empty_body_is_rejected() {
        assert!(matches!(
            parse_when("30분 뒤", &now()),
            Err(Error::EmptyReminder)
        ));
    }

    #[test]
    fn unknown_format_is_rejected() {
        assert!(matches!(
            parse_when("언젠가 청소", &now()),
            Err(Error::InvalidTime(_))
        ));
        assert!(matches!(
            parse_when("내일 25:00 x", &now()),
            Err(Error::InvalidTime(_))
        ));
        assert!(matches!(
            parse_when("0분 뒤 x", &now()),
            Err(Error::InvalidTime(_))
        ));
        assert!(matches!(parse_when("", &now()), Err(Error::InvalidTime(_))));
    }

    #[test]
    fn display_uses_timezone_and_korean_weekday() {
        assert_eq!(
            display(seoul(2026, 12, 24, 9, 0), &Seoul),
            "2026-12-24(목) 09:00"
        );
        assert_eq!(
            display(seoul(2026, 12, 24, 9, 0), &Utc),
            "2026-12-24(목) 00:00"
        );
    }

    #[test]
    fn result_has_no_subseconds() {
        let now =
            Seoul.with_ymd_and_hms(2026, 12, 23, 14, 0, 0).unwrap() + Duration::milliseconds(750);
        let (at, _) = parse_when("10분 뒤 x", &now).unwrap();
        assert_eq!(at.nanosecond(), 0);
    }
}
