//! The Network screen on the drawing side: the connection in use, Configure IP, the manual forms and the connection
//! test. Slint decides the text; this maps the core's state to numbers, and the addresses and names to strings (data).
//! The codes are read by `screens/netconf.slint`, `screens/netform.slint` and `components/keyboard.slint`.

use super::{MainWindow, TestItem};
use crate::core::{ActiveLink, Check, Core, FormError, LinkKind, NetconfState, NetconfView, Outcome, Reason};
use slint::{ModelRc, SharedString, VecModel};

pub fn draw(w: &MainWindow, core: &Core) {
    let net = core.netconf();
    let link = core.net().snapshot().link.as_ref();
    // The IPv4 address without the prefix, for the Settings row.
    w.set_net_summary(link.and_then(|l| l.address).map(|(a, _)| a.to_string()).unwrap_or_default().into());
    w.set_netconf_open(net.is_open());
    if !net.is_open() {
        return;
    }
    w.set_netconf_view(view_code(net.view()));
    w.set_netconf_focus(net.focus() as i32);
    draw_link(w, link);
    w.set_net_apply(apply_code(net));
    w.set_net_error(error_code(net.error()));
    let v = net.values();
    let values: Vec<SharedString> = [&v.address, &v.prefix, &v.gateway, &v.dns1, &v.dns2].into_iter().map(|s| s.as_str().into()).collect();
    w.set_net_values(ModelRc::new(VecModel::from(values)));
    w.set_net_testing(net.testing());
    w.set_net_lines(ModelRc::new(VecModel::from(test_lines(net))));
}

fn draw_link(w: &MainWindow, link: Option<&ActiveLink>) {
    let Some(l) = link else {
        w.set_net_link(false);
        return;
    };
    w.set_net_link(true);
    w.set_net_wifi(l.kind == LinkKind::Wifi);
    w.set_net_name(l.name.as_str().into());
    w.set_net_signal(l.signal.map_or(-1, i32::from));
    w.set_net_frequency(l.frequency_mhz.map_or(-1, |f| f as i32));
    w.set_net_speed(l.speed_mbps.map_or(-1, |s| s as i32));
    w.set_net_mac(l.mac.as_str().into());
    w.set_net_ipv4(l.address.map(|(a, p)| format!("{a}/{p}")).unwrap_or_default().into());
    w.set_net_gateway(l.gateway.map(|g| g.to_string()).unwrap_or_default().into());
    let dns: Vec<String> = l.dns.iter().map(|d| d.to_string()).collect();
    w.set_net_dns(dns.join(", ").into());
    w.set_net_ipv6(l.ipv6.as_deref().unwrap_or("").into());
    // 0 automatic, 1 manual address, 2 manual DNS (DHCP address).
    w.set_net_method(if l.manual {
        1
    } else if l.manual_dns {
        2
    } else {
        0
    });
}

/// `Core::NetconfView` as numbers: 0 details, 1 Configure IP, 2 Manual IP form, 3 Manual DNS form, 4 test.
fn view_code(view: NetconfView) -> i32 {
    match view {
        NetconfView::Details => 0,
        NetconfView::Menu => 1,
        NetconfView::Form(crate::core::FormKind::Manual) => 2,
        NetconfView::Form(crate::core::FormKind::Dns) => 3,
        NetconfView::Test => 4,
    }
}

/// 0 idle, 1 applying, 2 applied, 3 refused.
fn apply_code(net: &NetconfState) -> i32 {
    match (net.applying(), net.apply_result()) {
        (true, _) => 1,
        (false, Some(true)) => 2,
        (false, Some(false)) => 3,
        (false, None) => 0,
    }
}

/// `Core::FormError` as numbers (0 none).
fn error_code(error: Option<FormError>) -> i32 {
    match error {
        None => 0,
        Some(FormError::Address) => 1,
        Some(FormError::Prefix) => 2,
        Some(FormError::Gateway) => 3,
        Some(FormError::GatewayOutside) => 4,
        Some(FormError::Dns) => 5,
    }
}

/// The four lines of the test: waiting while it runs, then the results (gateway, DNS, Internet, PC).
fn test_lines(net: &NetconfState) -> Vec<TestItem> {
    if net.testing() {
        return (0..4).map(|kind| item(kind, 0, 0, -1)).collect();
    }
    net.lines().iter().map(|(check, outcome)| line(*check, *outcome)).collect()
}

fn line(check: Check, outcome: Outcome) -> TestItem {
    let kind = match check {
        Check::Gateway => 0,
        Check::Dns => 1,
        Check::Internet => 2,
        Check::Host => 3,
    };
    match outcome {
        Outcome::Ok { ms } => item(kind, 1, 0, ms.map_or(-1, |m| m as i32)),
        Outcome::Failed(reason) => item(kind, 2, reason_code(reason), -1),
        Outcome::Skipped => item(kind, 3, 0, -1),
    }
}

fn item(kind: i32, state: i32, reason: i32, ms: i32) -> TestItem {
    TestItem { kind, state, reason, ms }
}

/// `Core::Reason` as numbers (0 none); the .slint maps them to text.
fn reason_code(reason: Reason) -> i32 {
    match reason {
        Reason::Timeout => 1,
        Reason::Unreachable => 2,
        Reason::Refused => 3,
        Reason::NotResolved => 4,
        Reason::Offline => 5,
        Reason::NoInternet => 6,
        Reason::Portal => 7,
    }
}
