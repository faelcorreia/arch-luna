//! Pure parsing of the `/applist` answer: `<root status_code="200">` with one `<App>` per app (`<AppTitle>` and
//! `<ID>`, the other children are not used). Entities are decoded (`&amp;`, `&lt;`, character references), and an
//! app without a title (`<AppTitle/>`) keeps an empty name, as moonlight-qt does.

use crate::core::App;
use quick_xml::events::Event;
use quick_xml::XmlVersion;
use quick_xml::Reader;

/// Why the answer is not a list of apps: its `status_code` is not 200, or the XML is not the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListError {
    Status(u16),
    Invalid,
}

/// The apps of an `/applist` answer, in order.
pub fn parse_apps(xml: &str) -> Result<Vec<App>, ListError> {
    let mut reader = Reader::from_str(xml);
    let mut apps = Vec::new();
    let mut root_seen = false;
    let mut in_app = false;
    let mut field: Option<&'static str> = None;
    let mut title: Option<String> = None;
    let mut id: Option<String> = None;
    let mut text = String::new();
    loop {
        let event = reader.read_event().map_err(|_| ListError::Invalid)?;
        match event {
            Event::Start(e) | Event::Empty(e) if !root_seen => {
                if e.name().as_ref() != b"root" {
                    return Err(ListError::Invalid);
                }
                root_seen = true;
                let status = e
                    .attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == b"status_code")
                    .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok()?.parse::<u16>().ok())
                    .ok_or(ListError::Invalid)?;
                if status != 200 {
                    return Err(ListError::Status(status));
                }
            }
            Event::Start(e) if e.name().as_ref() == b"App" => {
                in_app = true;
                title = None;
                id = None;
            }
            Event::End(e) if e.name().as_ref() == b"App" && in_app => {
                in_app = false;
                let name = title.take().ok_or(ListError::Invalid)?;
                let app_id = id.take().and_then(|v| v.trim().parse::<u32>().ok()).ok_or(ListError::Invalid)?;
                apps.push(App { id: app_id, name });
            }
            Event::Empty(e) if in_app && e.name().as_ref() == b"AppTitle" => title = Some(String::new()),
            Event::Start(e) if in_app && e.name().as_ref() == b"AppTitle" => {
                field = Some("AppTitle");
                text.clear();
            }
            Event::Start(e) if in_app && e.name().as_ref() == b"ID" => {
                field = Some("ID");
                text.clear();
            }
            Event::Text(t) if field.is_some() => text.push_str(&t.decode().map_err(|_| ListError::Invalid)?),
            Event::GeneralRef(r) if field.is_some() => {
                if let Some(c) = r.resolve_char_ref().map_err(|_| ListError::Invalid)? {
                    text.push(c);
                } else {
                    let name = r.decode().map_err(|_| ListError::Invalid)?;
                    text.push(match name.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err(ListError::Invalid),
                    });
                }
            }
            Event::End(e) if field.is_some() => {
                match (field.take(), e.name().as_ref()) {
                    (Some("AppTitle"), b"AppTitle") => title = Some(std::mem::take(&mut text)),
                    (Some("ID"), b"ID") => id = Some(std::mem::take(&mut text)),
                    _ => return Err(ListError::Invalid),
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !root_seen {
        return Err(ListError::Invalid);
    }
    Ok(apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("fixtures/applist.xml");
    const NOT_AUTHORIZED: &str = include_str!("fixtures/not_authorized.xml");

    #[test]
    fn the_fixture_gives_its_apps_with_entities_decoded() {
        let apps = parse_apps(FIXTURE).unwrap();
        let got: Vec<(u32, &str)> = apps.iter().map(|a| (a.id, a.name.as_str())).collect();
        assert_eq!(got, [(881448767, "Desktop"), (1093255277, "Tom & Jerry <Deluxe>"), (7, "")]);
    }

    #[test]
    fn a_401_answer_is_a_status_error_not_a_list() {
        assert_eq!(parse_apps(NOT_AUTHORIZED), Err(ListError::Status(401)));
    }

    #[test]
    fn a_list_that_is_not_xml_or_has_no_root_is_invalid() {
        assert_eq!(parse_apps("<html><body>nope</body></html>"), Err(ListError::Invalid));
        assert_eq!(parse_apps("not xml at all <"), Err(ListError::Invalid));
        assert_eq!(parse_apps(""), Err(ListError::Invalid));
    }

    #[test]
    fn an_app_without_an_id_or_with_a_bad_id_is_invalid() {
        let no_id = r#"<root status_code="200"><App><AppTitle>A</AppTitle></App></root>"#;
        let bad_id = r#"<root status_code="200"><App><AppTitle>A</AppTitle><ID>x1</ID></App></root>"#;
        assert_eq!(parse_apps(no_id), Err(ListError::Invalid));
        assert_eq!(parse_apps(bad_id), Err(ListError::Invalid));
    }

    #[test]
    fn an_empty_root_is_an_empty_list() {
        assert_eq!(parse_apps(r#"<root status_code="200"/>"#), Ok(Vec::new()));
    }
}
