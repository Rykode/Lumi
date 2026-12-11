//! Finds a one-time code (a login or verification number) in a notification, so the island can offer to copy it.

const WORDS: [&str; 9] = ["code", "otp", "verification", "verify", "passcode", "password", "one-time", "security", "pin"];

/// The code in the text: a run of 4 to 8 digits (or two runs of 3 to 4 split by a space or a dash, like
/// "123 456"), in a message that talks about a code. Digits only, so the pasted code is clean.
pub fn find(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    if !lower.split(|c: char| !c.is_alphanumeric() && c != '-').any(|word| WORDS.contains(&word)) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    // Every number that could be the code, with where it starts.
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !chars[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && chars[at].is_ascii_digit() {
            at += 1;
        }
        let first: String = chars[start..at].iter().collect();
        // Part of a word, an address or a number with a point in it is not a code; a full stop after it is fine.
        let digit = |i: Option<usize>| i.and_then(|i| chars.get(i)).is_some_and(char::is_ascii_digit);
        let glued = |i: usize, next: Option<usize>| {
            chars.get(i).is_some_and(|c| c.is_alphabetic() || *c == '@' || (matches!(c, '.' | ',' | ':' | '/') && digit(next)))
        };
        if (start > 0 && glued(start - 1, start.checked_sub(2))) || glued(at, Some(at + 1)) {
            continue;
        }
        // Two groups ("123 456", "1234 5678") are one code; the split is tried first, so the first group of a
        // 4+4 code is not taken for a whole one.
        if (3..=4).contains(&first.len())
            && matches!(chars.get(at), Some(' ' | '-'))
            && let Some(rest) = chars.get(at + 1..).map(|r| r.iter().take_while(|c| c.is_ascii_digit()).collect::<String>())
            && (3..=4).contains(&rest.len())
            && !glued(at + 1 + rest.len(), Some(at + 2 + rest.len()))
        {
            found.push((start, first + &rest));
            at += 1 + rest.len();
            continue;
        }
        // A number followed by -12 or /12 is a date or a range, not a code.
        if matches!(chars.get(at), Some('-' | '/')) && digit(Some(at + 1)) {
            continue;
        }
        if (4..=8).contains(&first.len()) {
            found.push((start, first));
        }
    }
    // The one the message points at ("code is 482913", "OTP: 482913") wins over an amount or a date before it.
    let pointed = |start: usize| {
        let before: String = chars[start.saturating_sub(16)..start].iter().collect::<String>().to_lowercase();
        let before = before.trim_end();
        before.ends_with(':') || before.ends_with(" is") || WORDS.iter().any(|w| before.ends_with(w))
    };
    found.iter().find(|(start, _)| pointed(*start)).or_else(|| found.first()).map(|(_, code)| code.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_next_to_the_word_code_is_the_code() {
        assert_eq!(find("Your verification code is 482913. Do not share it."), Some("482913".into()));
        assert_eq!(find("G-204117 is your Google verification code"), Some("204117".into()));
        assert_eq!(find("Use 1234 as your login PIN"), Some("1234".into()));
        assert_eq!(find("Your code: 123 456"), Some("123456".into()));
        assert_eq!(find("OTP for transaction of Rs.2500 at Amazon is 482913"), Some("482913".into()), "the one the message points at");
        assert_eq!(find("Your password was changed on 2024-12-11"), None, "a date is not a code");
        assert_eq!(find("Your code is 482913 on 2024-12-11"), Some("482913".into()));
        assert_eq!(find("Your code: 1234 5678"), Some("12345678".into()));
        assert_eq!(find("Your code: 1234 567"), Some("1234567".into()));
        assert_eq!(find("OTP 987-654 valid for 5 minutes"), Some("987654".into()));
    }

    #[test]
    fn what_does_not_talk_about_a_code_is_not_one() {
        assert_eq!(find("Meeting at 10:30 in room 4521"), None);
        assert_eq!(find("Your order 48291037 has shipped"), None);
        assert_eq!(find(""), None);
        assert_eq!(find("Your order 48291037 is shipping today"), None);
        assert_eq!(find("Alex pinned a message: room 4521"), None);
        assert_eq!(find("Scan the barcode 4821"), None);
    }

    #[test]
    fn numbers_that_are_not_codes_are_skipped() {
        assert_eq!(find("Verification code 12 is too short"), None);
        assert_eq!(find("Your code: 123456789 is not eight digits or fewer"), None);
        assert_eq!(find("Code sent to user12345 and 3.14159, 2024/12/11"), None);
        assert_eq!(find("Your code is 555123 (sent at 10:32)"), Some("555123".into()));
    }
}
