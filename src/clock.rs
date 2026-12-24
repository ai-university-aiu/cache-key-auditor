// Define the clock trait - Purpose: Waiver expiry can be tested on any date
pub trait Clock {
    // Give today's date as days since 1970 - Purpose: Days compare easily
    fn clock_today(&self) -> i64;
}

// Define the system clock - Purpose: The real date
pub struct SystemClock;

// Implement the system clock - Purpose: Universal time, the same on every platform
impl Clock for SystemClock {
    // Read the date - Purpose: Whole days since 1970
    fn clock_today(&self) -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|span| (span.as_secs() / 86_400) as i64).unwrap_or(0) }
}

// Define a fixed clock - Purpose: Tests and the current_date option
pub struct FixedClock(pub i64);

// Implement the fixed clock - Purpose: Always the same answer
impl Clock for FixedClock {
    // Return the date - Purpose: As given
    fn clock_today(&self) -> i64 { self.0 }
}

// Define a function that reads a date - Purpose: Dates are written as year, month, day
pub fn clock_parse_date(text: &str) -> Option<i64> {
    // Split the parts - Purpose: Exactly three are allowed
    let parts: Vec<&str> = text.split('-').collect();
    // Check the shape - Purpose: Four, two and two digits
    if parts.len() != 3 || [4, 2, 2].iter().zip(&parts).any(|(length, part)| part.len() != *length || !part.bytes().all(|b| b.is_ascii_digit())) { return None; }
    // Read the numbers - Purpose: Checked above
    let (year, month, day): (i64, i64, i64) = (parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?);
    // Find the leap year - Purpose: February has one more day
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    // Find the month length - Purpose: Refuse dates that do not exist
    let length = match month { 2 => 28 + i64::from(leap), 4 | 6 | 9 | 11 => 30, 1..=12 => 31, _ => 0 };
    // Refuse a bad day - Purpose: No silent rollover
    if day < 1 || day > length { return None; }
    // Shift the year to start in March - Purpose: Standard civil date arithmetic
    let shifted = if month <= 2 { year - 1 } else { year };
    // Find the four hundred year era - Purpose: The calendar repeats
    let era = shifted.div_euclid(400);
    // Find the year within the era - Purpose: Part of the arithmetic
    let year_of_era = shifted - era * 400;
    // Find the day within the year - Purpose: Months counted from March
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    // Combine into days since 1970 - Purpose: The result
    Some(era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468)
}
