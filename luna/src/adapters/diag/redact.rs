//! Lines of Moonlight's log that carry a secret, removed before a log tail goes into a report or a support log (item
//! 62). Pure: `scrub` is applied once, in `net::log_tail`, so `diag.txt` and `luna-logs/` both get it. Tests here.

/// Marks of a line that carries a secret. moonlight-qt prints every pairing request as a URL (`Executing request`,
/// `nvhttp.cpp`), and the pairing requests carry the client certificate and the pairing challenges in hex
/// (`nvpairingmanager.cpp`); a PEM block or a PIN would be printed the same way, so those lines go too.
const SECRET_MARKS: [&str; 4] = ["clientcert=", "clientchallenge=", "serverchallengeresp=", "clientpairingsecret="];

/// The text without the lines that carry a secret: a line with one of `SECRET_MARKS`, a line with the word `PIN`
/// (any case; `pinned` is not it), and a PEM block whole, from its `-----BEGIN` line to its `-----END` line. The
/// other lines are kept byte for byte.
pub fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_pem = false;
    for line in text.split_inclusive('\n') {
        if line.contains("-----BEGIN") {
            in_pem = true;
        }
        let secret = in_pem || SECRET_MARKS.iter().any(|m| line.contains(m)) || has_pin_word(line);
        if line.contains("-----END") {
            in_pem = false;
        }
        if !secret {
            out.push_str(line);
        }
    }
    out
}

/// Whether a word of the line is `PIN` in any case (the words are split at each character that is not a letter or
/// digit, so `--pin 1234` has one and `pinned` has none).
fn has_pin_word(line: &str) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w.eq_ignore_ascii_case("pin"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_drops_the_pairing_urls_of_moonlight_and_keeps_the_rest() {
        let log = "Executing request: https://10.0.0.5:47989/pair?devicename=roth&updateState=1&phrase=getservercert&salt=00ff&clientcert=3082\n\
                   Executing request: https://10.0.0.5:47989/pair?devicename=roth&clientchallenge=ab12\n\
                   Executing request: https://10.0.0.5:47989/pair?devicename=roth&serverchallengeresp=cd34\n\
                   Executing request: https://10.0.0.5:47989/pair?devicename=roth&clientpairingsecret=ef56\n\
                   Executing request: https://10.0.0.5:47984/applist?uniqueid=0123\n\
                   Launch response: <root status_code=\"200\"/>\n";
        assert_eq!(
            scrub(log),
            "Executing request: https://10.0.0.5:47984/applist?uniqueid=0123\nLaunch response: <root status_code=\"200\"/>\n"
        );
    }

    #[test]
    fn scrub_drops_a_pem_block_whole_and_a_pin_line_but_not_pinned() {
        let log = "start\n-----BEGIN CERTIFICATE-----\nMIIBszCCAVmgAwIBAgIU\nabcdef==\n-----END CERTIFICATE-----\n\
                   pair host --pin 1234\nPIN: 4321\nsrvcert pinned for the host\nend\n";
        let out = scrub(log);
        assert_eq!(out, "start\nsrvcert pinned for the host\nend\n");
        assert!(!out.contains("MIIB") && !out.contains("1234") && !out.contains("4321"));
    }

    #[test]
    fn a_log_tail_handed_to_a_report_has_no_pairing_line() {
        let path = std::env::temp_dir().join(format!("luna-redact-tail-{}.log", std::process::id()));
        std::fs::write(
            &path,
            "Executing request: https://h:47989/pair?clientcert=3082&salt=aa\nExecuting request: https://h:47984/applist\n",
        )
        .unwrap();
        let tail = super::super::net::log_tail(path.to_str().unwrap());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(tail, "Executing request: https://h:47984/applist");
    }

    #[test]
    fn scrub_keeps_text_without_marks_byte_for_byte() {
        let log = "line one\r\nline two without newline";
        assert_eq!(scrub(log), log);
        assert_eq!(scrub(""), "");
    }
}
