//! The birthday of a contact: `1980-02-03`, or `--02-03` when its year is not known.

/// `text` in this form, whichever a card or the user wrote; none when it is not a day.
pub fn read(text: &str) -> Option<String> {
    let day = text.trim().split(['T', ' ']).next()?;
    let digits: String = day.chars().filter(char::is_ascii_digit).collect();
    let shape: String = day.chars().map(|c| if c.is_ascii_digit() { '9' } else { c }).collect();
    let (year, rest) = match shape.as_str() {
        "9999-99-99" | "99999999" => (&digits[..4], &digits[4..]),
        "--99-99" | "--9999" => ("-", &digits[..]),
        _ => return None,
    };
    let (month, day): (u8, u8) = (rest[..2].parse().ok()?, rest[2..].parse().ok()?);
    let most = match month { 2 => if year.parse::<u16>().is_ok_and(|y| !y.is_multiple_of(4) || y.is_multiple_of(100) && !y.is_multiple_of(400)) { 28 } else { 29 }, 4 | 6 | 9 | 11 => 30, 1..=12 => 31, _ => 0 };
    (1..=most).contains(&day).then(|| format!("{year}-{}-{}", &rest[..2], &rest[2..]))
}

#[cfg(test)]
#[test]
fn days_read() {
    for (text, day) in [(" 1980-02-03 ", "1980-02-03"), ("19800203", "1980-02-03"), ("1980-02-03T00:00:00Z", "1980-02-03"), ("--0229", "--02-29"), ("--12-31", "--12-31"), ("2000-02-29", "2000-02-29")] { assert_eq!(read(text).as_deref(), Some(day), "{text}"); }
    for no in ["", "3/2/1980", "1980-13-01", "1980-00-10", "1981-02-29", "1900-02-29", "1980-04-31", "1980-02-00", "é980-02-03", "soon"] { assert_eq!(read(no), None, "{no}"); }
}
