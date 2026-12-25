//! Sends email over SMTP; the password is kept in Windows Credential Manager.

use crate::db::{parse_date, err_str, Guarantee, Settings, AppResult, DueReminder};
use chrono::Datelike;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, Message, SmtpTransport, Transport};
use std::collections::BTreeMap;
use std::time::Duration;

fn password_entry() -> AppResult<keyring::Entry> {
    keyring::Entry::new("SoTheoDoiThuBaoLanh", "smtp").map_err(err_str)
}

pub fn save_password(password: &str) -> AppResult<()> {
    // Google shows app passwords as 4 groups separated by spaces.
    let password: String = password.split_whitespace().collect();
    password_entry()?
        .set_password(&password)
        .map_err(|e| format!("Không lưu được mật khẩu vào Windows Credential Manager: {e}"))
}

fn read_password() -> AppResult<String> {
    password_entry()?
        .get_password()
        .map_err(|_| "Chưa lưu mật khẩu ứng dụng trong trang Cấu hình".into())
}

pub fn has_password() -> bool {
    read_password().is_ok()
}

pub fn validate_email(e: &str) -> AppResult<Address> {
    e.trim()
        .parse()
        .map_err(|_| format!("Email không hợp lệ: {e}"))
}

pub fn connect(host: &str, port: u16) -> AppResult<lettre::transport::smtp::SmtpTransportBuilder> {
    // 465 is TLS from the start; other ports must upgrade with STARTTLS.
    let b = if port == 465 {
        SmtpTransport::relay(host)
    } else {
        SmtpTransport::starttls_relay(host)
    };
    Ok(b.map_err(err_str)?
        .port(port)
        .timeout(Some(Duration::from_secs(20))))
}

pub fn send(h: &Settings, recipients: &[String], subject: &str, text: String, html: String) -> AppResult<()> {
    if h.sender_email.is_empty() {
        return Err("Chưa cấu hình email gửi".into());
    }
    if recipients.is_empty() {
        return Err("Chưa có email nhận thông báo".into());
    }
    let sender = (!h.sender_name.trim().is_empty()).then(|| h.sender_name.trim().to_string());
    let mut m = Message::builder()
        .from(Mailbox::new(sender, validate_email(&h.sender_email)?))
        .subject(subject);
    for e in recipients {
        m = m.to(Mailbox::new(None, validate_email(e)?));
    }
    let m = m
        .multipart(MultiPart::alternative_plain_html(text, html))
        .map_err(err_str)?;
    connect(&h.smtp_host, h.smtp_port)?
        .credentials(Credentials::new(h.sender_email.clone(), read_password()?))
        .build()
        .send(&m)
        .map(|_| ())
        .map_err(|e| {
            let s = e.to_string();
            if s.contains("535") || s.contains("534") {
                format!("Sai email hoặc mật khẩu ứng dụng. Chi tiết: {s}")
            } else if e.is_permanent() || e.is_transient() {
                format!("Máy chủ mail từ chối: {s}")
            } else {
                format!("Không kết nối được máy chủ mail: {s}")
            }
        })
}

/// Default recipients plus the guarantee's own, without duplicates.
pub fn recipients_for(h: &Settings, b: &Guarantee) -> Vec<String> {
    let mut list: Vec<String> = vec![];
    for e in h.recipients.iter().chain(&b.emails) {
        if !list.iter().any(|x| x.eq_ignore_ascii_case(e)) {
            list.push(e.clone());
        }
    }
    list
}

pub fn days_left_text(days_left: i64) -> String {
    match days_left {
        0 => "hết hạn hôm nay".into(),
        n if n > 0 => format!("còn {n} ngày là hết hạn"),
        n => format!("đã quá hạn {} ngày", -n),
    }
}

/// Dates are written out so that readers do not mix up day and month.
fn long_date(s: &str) -> String {
    parse_date(s)
        .map(|d| format!("ngày {} tháng {} năm {}", d.day(), d.month(), d.year()))
        .unwrap_or_default()
}

pub fn format_amount(n: i64) -> String {
    let s = n.to_string();
    let mut r = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            r.push(',');
        }
        r.push(ch);
    }
    r
}

/// Short name identifying a guarantee in subjects and notifications.
pub fn short_name(b: &Guarantee) -> String {
    let v: Vec<&str> = [&b.customer, &b.project, &b.guarantee_no]
        .into_iter()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    if v.is_empty() {
        b.contract_no.clone()
    } else {
        v.join(" - ")
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// Returns (subject, plain text, HTML).
pub fn compose(n: &DueReminder) -> (String, String, String) {
    let b = &n.guarantee;
    let remaining = days_left_text(n.days_left);
    let subject = format!("[Nhắc bảo lãnh] {}: {remaining}", short_name(b)).replace(['\r', '\n'], " ");
    let intro = format!(
        "Thư bảo lãnh số {} {remaining} ({}).",
        if b.guarantee_no.is_empty() { "(chưa có)" } else { &b.guarantee_no },
        long_date(&b.expiry_date)
    );
    let items: Vec<(&str, String)> = [
        ("Số HĐ", b.contract_no.clone()),
        ("Khách hàng", b.customer.clone()),
        ("Dự án", b.project.clone()),
        ("Loại bảo lãnh", crate::category::selected_names(b, crate::category::GUARANTEE_TYPE)),
        ("Ngân hàng phát hành", b.bank.clone()),
        ("Số thư bảo lãnh", b.guarantee_no.clone()),
        ("Ngày phát hành", b.issue_date.as_deref().map(long_date).unwrap_or_default()),
        ("Giá trị", format_amount(b.amount)),
        ("Ngày hết hạn", long_date(&b.expiry_date)),
        ("Có phải gia hạn không", if b.needs_renewal { "Có" } else { "Không" }.into()),
        ("Ghi chú", b.note.clone()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();

    let text = format!(
        "{intro}\n\n{}\n",
        items.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
    );
    let rows: String = items
        .iter()
        .map(|(k, v)| {
            format!(
                "<tr><td style=\"padding:6px 16px 6px 0;color:#555;vertical-align:top\">{k}</td>\
                 <td style=\"padding:6px 0\">{}</td></tr>",
                escape_html(v)
            )
        })
        .collect();
    let html = format!(
        "<div style=\"font-family:Arial,sans-serif;font-size:14px;color:#222\">\
         <p style=\"font-size:16px\"><b>{}</b></p><table style=\"border-collapse:collapse\">{rows}</table></div>",
        escape_html(&intro)
    );
    (subject, text, html)
}

/// Groups reminders into emails: guarantees with the same recipients share one email, to avoid
/// sending hundreds at once after a long time without being able to send.
pub fn group_emails<'a>(h: &Settings, list: &'a [DueReminder]) -> Vec<(Vec<String>, Vec<&'a DueReminder>)> {
    let mut groups: BTreeMap<Vec<String>, (Vec<String>, Vec<&DueReminder>)> = BTreeMap::new();
    for n in list {
        let recipients = recipients_for(h, &n.guarantee);
        let mut key: Vec<String> = recipients.iter().map(|e| e.to_lowercase()).collect();
        key.sort();
        groups.entry(key).or_insert_with(|| (recipients, vec![])).1.push(n);
    }
    groups.into_values().collect()
}

/// Maximum number of rows in a digest email.
const MAX_ROWS: usize = 100;

/// Digest email for several guarantees. Returns the same as `compose`.
pub fn compose_digest(list: &[&DueReminder]) -> (String, String, String) {
    let (mut upcoming, mut overdue): (Vec<&DueReminder>, Vec<&DueReminder>) = list.iter().partition(|n| n.days_left >= 0);
    upcoming.sort_by_key(|n| n.days_left);
    overdue.sort_by_key(|n| -n.days_left);

    let intro = format!("Có {} thư bảo lãnh cần chú ý.", list.len());
    let subject = match upcoming.first() {
        Some(n) => format!("[Nhắc bảo lãnh] {} thư cần chú ý, gần nhất {}", list.len(), days_left_text(n.days_left)),
        None => format!("[Nhắc bảo lãnh] {} thư đã quá hạn", list.len()),
    };
    let mut text = format!("{intro}\n");
    let mut html = format!(
        "<div style=\"font-family:Arial,sans-serif;font-size:14px;color:#222\">\
         <p style=\"font-size:16px\"><b>{intro}</b></p>"
    );
    const CELL_STYLE: &str = "border:1px solid #ccc;padding:6px 8px;text-align:left;vertical-align:top";
    const COLUMNS: [&str; 9] = [
        "Thời hạn", "Ngày hết hạn", "Khách hàng", "Dự án", "Số HĐ", "Số thư bảo lãnh", "Ngân hàng", "Giá trị", "Gia hạn",
    ];
    let mut rows_left = MAX_ROWS;
    for (heading, entries) in [("Chưa hết hạn", upcoming), ("Đã quá hạn", overdue)] {
        let shown = &entries[..entries.len().min(rows_left)];
        rows_left -= shown.len();
        if shown.is_empty() {
            continue;
        }
        text += &format!("\n{heading} ({} thư)\n", entries.len());
        html += &format!(
            "<p><b>{heading} ({} thư)</b></p><table style=\"border-collapse:collapse;font-size:13px\"><tr>",
            entries.len()
        );
        for t in COLUMNS {
            html += &format!("<th style=\"{CELL_STYLE};background:#eef3e2\">{t}</th>");
        }
        html += "</tr>";
        for n in shown {
            let b = &n.guarantee;
            let cells = [
                days_left_text(n.days_left),
                long_date(&b.expiry_date),
                b.customer.clone(),
                b.project.clone(),
                b.contract_no.clone(),
                b.guarantee_no.clone(),
                b.bank.clone(),
                format_amount(b.amount),
                if b.needs_renewal { "Có" } else { "Không" }.into(),
            ];
            text += &format!("- {}: {} ({})\n", short_name(b), cells[0], cells[1]);
            html += "<tr>";
            for v in &cells {
                html += &format!("<td style=\"{CELL_STYLE}\">{}</td>", escape_html(v));
            }
            html += "</tr>";
        }
        html += "</table>";
    }
    if list.len() > MAX_ROWS {
        let more = format!("Và {} thư khác, xem trong ứng dụng.", list.len() - MAX_ROWS);
        text += &format!("\n{more}\n");
        html += &format!("<p>{more}</p>");
    }
    html += "</div>";
    (subject, text, html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn due_in(id: i64, days_left: i64, emails: &[&str]) -> DueReminder {
        DueReminder {
            id,
            attempts: 0,
            days_left,
            guarantee: Guarantee {
                customer: format!("KH<{id}>"),
                expiry_date: "2027-01-20".into(),
                emails: emails.iter().map(|e| e.to_string()).collect(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn same_recipients_share_one_email() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::init_schema(&c).unwrap();
        let mut h = crate::db::load_settings(&c).unwrap();
        h.recipients = vec!["a@b.vn".into()];

        // Grouped from 2 guarantees on.
        let list = [due_in(1, 5, &[]), due_in(2, 5, &[])];
        assert_eq!(group_emails(&h, &list[..1]).len(), 1);
        assert_eq!(group_emails(&h, &list).len(), 1);

        // Different recipients never share an email; order and letter case do not matter.
        let mut list: Vec<_> = (1..=300).map(|i| due_in(i, 5, &[])).collect();
        list.extend((301..=302).map(|i| due_in(i, 5, &["x@b.vn", "y@b.vn"])));
        list.extend((303..=304).map(|i| due_in(i, 5, &["Y@b.vn", "x@b.vn"])));
        list.push(due_in(305, 5, &["rieng@b.vn"]));
        let result = group_emails(&h, &list);
        let mut sizes: Vec<_> = result.iter().map(|(t, n)| (n.len(), t.len())).collect();
        sizes.sort();
        assert_eq!(sizes, [(1, 2), (4, 3), (300, 1)]);
    }

    #[test]
    fn digest_lists_nearest_expiry_first() {
        let list = [due_in(1, -9, &[]), due_in(2, 8, &[]), due_in(3, 0, &[]), due_in(4, -1, &[])];
        let (t, c, h) = compose_digest(&list.iter().collect::<Vec<_>>());
        assert_eq!(t, "[Nhắc bảo lãnh] 4 thư cần chú ý, gần nhất hết hạn hôm nay");
        let positions: Vec<_> = [3, 2, 4, 1].iter().map(|i| c.find(&format!("KH<{i}>")).unwrap()).collect();
        assert!(positions.is_sorted());
        assert!(h.contains("KH&lt;1&gt;") && !h.contains("KH<") && !c.contains("thư khác"));

        // Above 100 rows, overdue ones are cut first.
        let list: Vec<_> = (1..=130).map(|i| due_in(i, if i <= 90 { 5 } else { -5 }, &[])).collect();
        let (_, c, h) = compose_digest(&list.iter().collect::<Vec<_>>());
        assert_eq!((c.matches("KH<").count(), h.matches("KH&lt;").count()), (100, 100));
        assert!(c.contains("Chưa hết hạn (90 thư)") && c.contains("Đã quá hạn (40 thư)"));
        assert!(c.contains("Và 30 thư khác"));

        let list: Vec<_> = (1..=4).map(|i| due_in(i, -i, &[])).collect();
        let (t, c, _) = compose_digest(&list.iter().collect::<Vec<_>>());
        assert!(t.ends_with("4 thư đã quá hạn") && !c.contains("Chưa hết hạn"));
        if let Ok(f) = std::env::var("SAMPLE_EMAIL") {
            let list: Vec<_> = (1..=9).map(|i| due_in(i, i - 4, &[])).collect();
            std::fs::write(f, compose_digest(&list.iter().collect::<Vec<_>>()).2).unwrap();
        }
    }

    #[test]
    fn text_depends_on_days_left() {
        let mut n = DueReminder {
            id: 1,
            attempts: 0,
            days_left: 3,
            guarantee: Guarantee {
                customer: "REICH <A&B>".into(),
                guarantee_no: "MD1".into(),
                amount: 1158828509,
                expiry_date: "2027-01-20".into(),
                ..Default::default()
            },
        };
        let (t, c, h) = compose(&n);
        assert!(t.ends_with("còn 3 ngày là hết hạn"));
        assert!(c.contains("1,158,828,509") && c.contains("ngày 20 tháng 1 năm 2027"));
        assert!(h.contains("REICH &lt;A&amp;B&gt;"));
        n.days_left = 0;
        assert!(compose(&n).0.ends_with("hết hạn hôm nay"));
        n.days_left = -2;
        assert!(compose(&n).0.ends_with("đã quá hạn 2 ngày"));
    }

    #[test]
    fn duplicate_address_receives_once() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::init_schema(&c).unwrap();
        let mut h = crate::db::load_settings(&c).unwrap();
        h.recipients = vec!["a@b.vn".into(), "c@d.vn".into()];
        let b = Guarantee { emails: vec!["a@b.vn".into(), "C@D.vn".into(), "rieng@b.vn".into()], ..Default::default() };
        assert_eq!(recipients_for(&h, &b), ["a@b.vn", "c@d.vn", "rieng@b.vn"]);
    }

    /// Needs network: cargo test -- --ignored. Only does the TLS handshake, no login.
    #[test]
    #[ignore]
    fn gmail_handshake() {
        for port in [587, 465] {
            assert!(connect("smtp.gmail.com", port).unwrap().build().test_connection().unwrap());
        }
    }
}
