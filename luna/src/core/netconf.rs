//! Network screen (Settings > Network): the details of the connection in use, "Configure IP" (automatic, manual IP,
//! manual DNS), and "Test connection". Pure: the owner `adapters/network.rs` sets the IP and `adapters/netprobe.rs`
//! runs the probes; the forms' checks are in `netconf/form.rs`, the tests in `netconf/tests.rs`. The screen's text is
//! in `ui/screens/netconf.slint` and `ui/screens/netform.slint`.

mod form;
#[cfg(test)]
mod tests;

pub use form::{FormError, Values};

use super::types::{Action, ActiveLink, Check, Connectivity, Event, Focus, IpConfig, NetField, NetconfAction, Outcome, Reason, Request};
use super::Core;

/// The screen's view. `Form` is the Manual IP form (with its fields) or the Manual DNS form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Details,
    /// Configure IP: automatic, manual IP, manual DNS.
    Menu,
    Form(FormKind),
    /// Connection test: its four lines.
    Test,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    Manual,
    Dns,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetconfState {
    open: bool,
    view: View,
    focus: usize,
    values: Values,
    /// The last check of the form failed (cleared by the next edit or by a new form).
    error: Option<FormError>,
    /// An IP change is in progress (`Request::NetApply` sent, no answer yet).
    applying: bool,
    /// The last change: `Some(true)` applied, `Some(false)` refused by the owner.
    apply_result: Option<bool>,
    testing: bool,
    /// The four lines of the test, in `Check` order (None until the first result).
    lines: Option<Vec<(Check, Outcome)>>,
}

impl NetconfState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn values(&self) -> &Values {
        &self.values
    }

    pub fn error(&self) -> Option<FormError> {
        self.error
    }

    pub fn applying(&self) -> bool {
        self.applying
    }

    pub fn apply_result(&self) -> Option<bool> {
        self.apply_result
    }

    pub fn testing(&self) -> bool {
        self.testing
    }

    pub fn lines(&self) -> &[(Check, Outcome)] {
        self.lines.as_deref().unwrap_or(&[])
    }

    /// Items of the current view: 2 on the details, 3 on the menu, the fields and Apply on a form, 1 on the test.
    pub fn item_count(&self) -> usize {
        match self.view {
            View::Details => 2,
            View::Menu => 3,
            View::Form(kind) => form_fields(kind).len() + 1,
            View::Test => 1,
        }
    }
}

/// The fields of each form, in the order they are listed. Apply comes after them.
pub fn form_fields(kind: FormKind) -> &'static [NetField] {
    match kind {
        FormKind::Manual => &[NetField::Address, NetField::Prefix, NetField::Gateway, NetField::Dns1, NetField::Dns2],
        FormKind::Dns => &[NetField::Dns1, NetField::Dns2],
    }
}

/// Longest text of a field on the keyboard.
pub fn field_max_len(field: NetField) -> usize {
    form::max_len(field)
}

/// The line "Internet": the NetworkManager connectivity check (no probe).
pub fn internet_outcome(connectivity: Connectivity) -> Outcome {
    match connectivity {
        Connectivity::Full => Outcome::Ok { ms: None },
        Connectivity::Limited => Outcome::Failed(Reason::NoInternet),
        Connectivity::Portal => Outcome::Failed(Reason::Portal),
        Connectivity::Offline | Connectivity::Unknown => Outcome::Failed(Reason::Offline),
    }
}

impl Core {
    pub fn netconf(&self) -> &NetconfState {
        &self.netconf
    }

    pub(super) fn netconf_open(&self) -> bool {
        self.netconf.open
    }

    /// Opens the Network screen (Settings row 3) on the details; the link is read again.
    pub(super) fn open_netconf(&mut self) -> Vec<Request> {
        self.netconf = NetconfState { open: true, ..NetconfState::default() };
        vec![Request::RefreshNetwork]
    }

    /// Closes the Network screen; the focus goes back to its row in Settings.
    fn close_netconf(&mut self) {
        self.netconf = NetconfState::default();
        self.focus = Focus::Item(3);
    }

    /// The intent on the Network screen (the keyboard, when open, takes the controls before this).
    pub(super) fn netconf_action(&mut self, action: Action) -> NetconfAction {
        let count = self.netconf.item_count();
        let n = &mut self.netconf;
        match action {
            Action::Up => n.focus = n.focus.saturating_sub(1),
            Action::Down => n.focus = (n.focus + 1).min(count - 1),
            Action::Back => return self.netconf_back(),
            Action::Accept => return self.netconf_accept(),
            _ => {}
        }
        NetconfAction::Requests(Vec::new())
    }

    fn netconf_back(&mut self) -> NetconfAction {
        let n = &mut self.netconf;
        n.error = None;
        match n.view {
            View::Details => self.close_netconf(),
            View::Menu => {
                n.view = View::Details;
                n.focus = 0;
            }
            View::Form(kind) => {
                n.view = View::Menu;
                n.focus = if kind == FormKind::Manual { 1 } else { 2 };
            }
            View::Test => {
                n.view = View::Details;
                n.focus = 1;
            }
        }
        NetconfAction::Requests(Vec::new())
    }

    fn netconf_accept(&mut self) -> NetconfAction {
        let focus = self.netconf.focus;
        match self.netconf.view {
            View::Details => {
                self.netconf.focus = 0;
                if focus == 0 {
                    self.netconf.view = View::Menu;
                    NetconfAction::Requests(Vec::new())
                } else {
                    self.netconf.view = View::Test;
                    NetconfAction::Requests(vec![self.probe_request()])
                }
            }
            View::Menu => match focus {
                0 => self.apply_ip(IpConfig::Auto),
                1 => self.open_form(FormKind::Manual),
                _ => self.open_form(FormKind::Dns),
            },
            View::Form(kind) => {
                let fields = form_fields(kind);
                if focus < fields.len() {
                    let field = fields[focus];
                    return NetconfAction::Type { field, text: self.netconf.values.get(field).to_string() };
                }
                if self.netconf.applying {
                    return NetconfAction::Requests(Vec::new());
                }
                let checked = match kind {
                    FormKind::Manual => form::manual(&self.netconf.values),
                    FormKind::Dns => form::manual_dns(&self.netconf.values),
                };
                match checked {
                    Ok(config) => self.apply_ip(config),
                    Err(e) => {
                        self.netconf.error = Some(e);
                        NetconfAction::Requests(Vec::new())
                    }
                }
            }
            View::Test => {
                if self.netconf.testing {
                    return NetconfAction::Requests(Vec::new());
                }
                NetconfAction::Requests(vec![self.probe_request()])
            }
        }
    }

    /// Opens a form with the current values of the link (the DHCP ones when the profile is automatic).
    fn open_form(&mut self, kind: FormKind) -> NetconfAction {
        let link = self.net().snapshot().link.clone();
        self.netconf.values = link.as_ref().map(values_of).unwrap_or_default();
        self.netconf.view = View::Form(kind);
        self.netconf.focus = 0;
        self.netconf.error = None;
        NetconfAction::Requests(Vec::new())
    }

    /// Sends the change; the screen waits for the answer.
    fn apply_ip(&mut self, config: IpConfig) -> NetconfAction {
        self.netconf.applying = true;
        self.netconf.apply_result = None;
        self.netconf.error = None;
        NetconfAction::Requests(vec![Request::NetApply(config)])
    }

    /// The probe of the test: the gateway of the link and the first PC known (none is skipped).
    fn probe_request(&mut self) -> Request {
        self.netconf.testing = true;
        let gateway = self.net().snapshot().link.as_ref().and_then(|l| l.gateway);
        let host = self.hosts.first().map(|h| h.address.clone());
        Request::NetProbe { gateway, host }
    }

    /// A field of a form was typed (the keyboard closed with its text).
    pub(super) fn netconf_field_done(&mut self, field: NetField, text: &str) {
        self.netconf.values.set(field, text);
        self.netconf.error = None;
    }

    /// The owner's answers: the end of an IP change and the probes.
    pub(super) fn apply_netconf_event(&mut self, event: Event) -> Vec<Request> {
        match event {
            Event::NetApplied { ok } => {
                self.netconf.applying = false;
                self.netconf.apply_result = Some(ok);
                if ok {
                    self.netconf.view = View::Details;
                    self.netconf.focus = 0;
                    self.netconf.values = Values::default();
                }
            }
            Event::NetProbes { gateway, dns, host } => {
                self.netconf.testing = false;
                let internet = internet_outcome(self.net().snapshot().connectivity);
                self.netconf.lines = Some(vec![
                    (Check::Gateway, gateway),
                    (Check::Dns, dns),
                    (Check::Internet, internet),
                    (Check::Host, host),
                ]);
            }
            _ => {}
        }
        Vec::new()
    }
}

/// The form values of a link: its address, prefix, gateway and the DNS servers in use.
fn values_of(link: &ActiveLink) -> Values {
    let (address, prefix) = match link.address {
        Some((a, p)) => (a.to_string(), p.to_string()),
        None => (String::new(), String::new()),
    };
    let dns = |i: usize| link.dns.get(i).map(|d| d.to_string()).unwrap_or_default();
    Values {
        address,
        prefix,
        gateway: link.gateway.map(|g| g.to_string()).unwrap_or_default(),
        dns1: dns(0),
        dns2: dns(1),
    }
}
