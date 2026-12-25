//! Gửi email qua SMTP; mật khẩu nằm trong Windows Credential Manager.

use crate::db::{doc_ngay, loi, BaoLanh, CauHinh, KetQua, NhacDenHan};
use chrono::Datelike;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, Message, SmtpTransport, Transport};
use std::collections::BTreeMap;
use std::time::Duration;

fn khoa_mat_khau() -> KetQua<keyring::Entry> {
    keyring::Entry::new("SoTheoDoiThuBaoLanh", "smtp").map_err(loi)
}

pub fn luu_mat_khau(mk: &str) -> KetQua<()> {
    // Google hiển thị mật khẩu ứng dụng thành 4 nhóm cách nhau bằng dấu cách.
    let mk: String = mk.split_whitespace().collect();
    khoa_mat_khau()?
        .set_password(&mk)
        .map_err(|e| format!("Không lưu được mật khẩu vào Windows Credential Manager: {e}"))
}

fn doc_mat_khau() -> KetQua<String> {
    khoa_mat_khau()?
        .get_password()
        .map_err(|_| "Chưa lưu mật khẩu ứng dụng trong trang Cấu hình".into())
}

pub fn co_mat_khau() -> bool {
    doc_mat_khau().is_ok()
}

pub fn kiem_tra_email(e: &str) -> KetQua<Address> {
    e.trim()
        .parse()
        .map_err(|_| format!("Email không hợp lệ: {e}"))
}

pub fn ket_noi(host: &str, port: u16) -> KetQua<lettre::transport::smtp::SmtpTransportBuilder> {
    // 465 là TLS ngay từ đầu; các cổng khác bắt buộc nâng cấp STARTTLS.
    let b = if port == 465 {
        SmtpTransport::relay(host)
    } else {
        SmtpTransport::starttls_relay(host)
    };
    Ok(b.map_err(loi)?
        .port(port)
        .timeout(Some(Duration::from_secs(20))))
}

pub fn gui(h: &CauHinh, toi: &[String], tieu_de: &str, chu: String, html: String) -> KetQua<()> {
    if h.email_gui.is_empty() {
        return Err("Chưa cấu hình email gửi".into());
    }
    if toi.is_empty() {
        return Err("Chưa có email nhận thông báo".into());
    }
    let ten = (!h.ten_gui.trim().is_empty()).then(|| h.ten_gui.trim().to_string());
    let mut m = Message::builder()
        .from(Mailbox::new(ten, kiem_tra_email(&h.email_gui)?))
        .subject(tieu_de);
    for e in toi {
        m = m.to(Mailbox::new(None, kiem_tra_email(e)?));
    }
    let m = m
        .multipart(MultiPart::alternative_plain_html(chu, html))
        .map_err(loi)?;
    ket_noi(&h.smtp_host, h.smtp_port)?
        .credentials(Credentials::new(h.email_gui.clone(), doc_mat_khau()?))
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

/// Email mặc định cộng email riêng của bản ghi, bỏ trùng.
pub fn nguoi_nhan(h: &CauHinh, b: &BaoLanh) -> Vec<String> {
    let mut ds: Vec<String> = vec![];
    for e in h.email_nhan.iter().chain(&b.emails) {
        if !ds.iter().any(|x| x.eq_ignore_ascii_case(e)) {
            ds.push(e.clone());
        }
    }
    ds
}

pub fn con_bao_nhieu(con_ngay: i64) -> String {
    match con_ngay {
        0 => "hết hạn hôm nay".into(),
        n if n > 0 => format!("còn {n} ngày là hết hạn"),
        n => format!("đã quá hạn {} ngày", -n),
    }
}

/// Viết ngày bằng chữ để người nhận không nhầm ngày với tháng.
fn ngay_chu(s: &str) -> String {
    doc_ngay(s)
        .map(|d| format!("ngày {} tháng {} năm {}", d.day(), d.month(), d.year()))
        .unwrap_or_default()
}

pub fn tien(n: i64) -> String {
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

/// Tên ngắn gọn để nhận ra thư bảo lãnh trong tiêu đề và thông báo.
pub fn ten_ngan(b: &BaoLanh) -> String {
    let v: Vec<&str> = [&b.khach_hang, &b.du_an, &b.so_thu]
        .into_iter()
        .map(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    if v.is_empty() {
        b.so_hd.clone()
    } else {
        v.join(" - ")
    }
}

fn thoat(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br>")
}

/// Trả về (tiêu đề, nội dung chữ, nội dung HTML).
pub fn soan(n: &NhacDenHan) -> (String, String, String) {
    let b = &n.bao_lanh;
    let con = con_bao_nhieu(n.con_ngay);
    let tieu_de = format!("[Nhắc bảo lãnh] {}: {con}", ten_ngan(b)).replace(['\r', '\n'], " ");
    let mo_dau = format!(
        "Thư bảo lãnh số {} {con} ({}).",
        if b.so_thu.is_empty() { "(chưa có)" } else { &b.so_thu },
        ngay_chu(&b.ngay_het_han)
    );
    let muc: Vec<(&str, String)> = [
        ("Số HĐ", b.so_hd.clone()),
        ("Khách hàng", b.khach_hang.clone()),
        ("Dự án", b.du_an.clone()),
        ("Loại bảo lãnh", crate::danh_muc::ten_da_chon(b, crate::danh_muc::LOAI_BAO_LANH)),
        ("Ngân hàng phát hành", b.ngan_hang.clone()),
        ("Số thư bảo lãnh", b.so_thu.clone()),
        ("Ngày phát hành", b.ngay_phat_hanh.as_deref().map(ngay_chu).unwrap_or_default()),
        ("Giá trị", tien(b.gia_tri)),
        ("Ngày hết hạn", ngay_chu(&b.ngay_het_han)),
        ("Có phải gia hạn không", if b.can_gia_han { "Có" } else { "Không" }.into()),
        ("Ghi chú", b.ghi_chu.clone()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .collect();

    let chu = format!(
        "{mo_dau}\n\n{}\n",
        muc.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n")
    );
    let dong: String = muc
        .iter()
        .map(|(k, v)| {
            format!(
                "<tr><td style=\"padding:6px 16px 6px 0;color:#555;vertical-align:top\">{k}</td>\
                 <td style=\"padding:6px 0\">{}</td></tr>",
                thoat(v)
            )
        })
        .collect();
    let html = format!(
        "<div style=\"font-family:Arial,sans-serif;font-size:14px;color:#222\">\
         <p style=\"font-size:16px\"><b>{}</b></p><table style=\"border-collapse:collapse\">{dong}</table></div>",
        thoat(&mo_dau)
    );
    (tieu_de, chu, html)
}

/// Chia các lần nhắc thành từng email: những thư có cùng người nhận thì chung một email,
/// để không gửi dồn hàng trăm email sau thời gian dài chưa gửi được.
pub fn chia_email<'a>(h: &CauHinh, ds: &'a [NhacDenHan]) -> Vec<(Vec<String>, Vec<&'a NhacDenHan>)> {
    let mut nhom: BTreeMap<Vec<String>, (Vec<String>, Vec<&NhacDenHan>)> = BTreeMap::new();
    for n in ds {
        let toi = nguoi_nhan(h, &n.bao_lanh);
        let mut khoa: Vec<String> = toi.iter().map(|e| e.to_lowercase()).collect();
        khoa.sort();
        nhom.entry(khoa).or_insert_with(|| (toi, vec![])).1.push(n);
    }
    nhom.into_values().collect()
}

/// Số dòng tối đa trong email tổng hợp.
const DONG_TOI_DA: usize = 100;

/// Email tổng hợp nhiều thư bảo lãnh. Trả về giống `soan`.
pub fn soan_tong_hop(ds: &[&NhacDenHan]) -> (String, String, String) {
    let (mut con, mut qua): (Vec<&NhacDenHan>, Vec<&NhacDenHan>) = ds.iter().partition(|n| n.con_ngay >= 0);
    con.sort_by_key(|n| n.con_ngay);
    qua.sort_by_key(|n| -n.con_ngay);

    let mo_dau = format!("Có {} thư bảo lãnh cần chú ý.", ds.len());
    let tieu_de = match con.first() {
        Some(n) => format!("[Nhắc bảo lãnh] {} thư cần chú ý, gần nhất {}", ds.len(), con_bao_nhieu(n.con_ngay)),
        None => format!("[Nhắc bảo lãnh] {} thư đã quá hạn", ds.len()),
    };
    let mut chu = format!("{mo_dau}\n");
    let mut html = format!(
        "<div style=\"font-family:Arial,sans-serif;font-size:14px;color:#222\">\
         <p style=\"font-size:16px\"><b>{mo_dau}</b></p>"
    );
    const O: &str = "border:1px solid #ccc;padding:6px 8px;text-align:left;vertical-align:top";
    const COT: [&str; 9] = [
        "Thời hạn", "Ngày hết hạn", "Khách hàng", "Dự án", "Số HĐ", "Số thư bảo lãnh", "Ngân hàng", "Giá trị", "Gia hạn",
    ];
    let mut cho = DONG_TOI_DA;
    for (ten, nhom) in [("Chưa hết hạn", con), ("Đã quá hạn", qua)] {
        let hien = &nhom[..nhom.len().min(cho)];
        cho -= hien.len();
        if hien.is_empty() {
            continue;
        }
        chu += &format!("\n{ten} ({} thư)\n", nhom.len());
        html += &format!(
            "<p><b>{ten} ({} thư)</b></p><table style=\"border-collapse:collapse;font-size:13px\"><tr>",
            nhom.len()
        );
        for t in COT {
            html += &format!("<th style=\"{O};background:#eef3e2\">{t}</th>");
        }
        html += "</tr>";
        for n in hien {
            let b = &n.bao_lanh;
            let o = [
                con_bao_nhieu(n.con_ngay),
                ngay_chu(&b.ngay_het_han),
                b.khach_hang.clone(),
                b.du_an.clone(),
                b.so_hd.clone(),
                b.so_thu.clone(),
                b.ngan_hang.clone(),
                tien(b.gia_tri),
                if b.can_gia_han { "Có" } else { "Không" }.into(),
            ];
            chu += &format!("- {}: {} ({})\n", ten_ngan(b), o[0], o[1]);
            html += "<tr>";
            for v in &o {
                html += &format!("<td style=\"{O}\">{}</td>", thoat(v));
            }
            html += "</tr>";
        }
        html += "</table>";
    }
    if ds.len() > DONG_TOI_DA {
        let them = format!("Và {} thư khác, xem trong ứng dụng.", ds.len() - DONG_TOI_DA);
        chu += &format!("\n{them}\n");
        html += &format!("<p>{them}</p>");
    }
    html += "</div>";
    (tieu_de, chu, html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nhac(id: i64, con_ngay: i64, emails: &[&str]) -> NhacDenHan {
        NhacDenHan {
            id,
            so_lan_thu: 0,
            con_ngay,
            bao_lanh: BaoLanh {
                khach_hang: format!("KH<{id}>"),
                ngay_het_han: "2027-01-20".into(),
                emails: emails.iter().map(|e| e.to_string()).collect(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn nhieu_thu_cung_nguoi_nhan_gop_mot_email() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::khoi_tao(&c).unwrap();
        let mut h = crate::db::doc_cau_hinh(&c).unwrap();
        h.email_nhan = vec!["a@b.vn".into()];

        // Từ 2 thư đã gộp.
        let ds = [nhac(1, 5, &[]), nhac(2, 5, &[])];
        assert_eq!(chia_email(&h, &ds[..1]).len(), 1);
        assert_eq!(chia_email(&h, &ds).len(), 1);

        // Khác người nhận thì không chung email; khác thứ tự hay chữ hoa vẫn là cùng người nhận.
        let mut ds: Vec<_> = (1..=300).map(|i| nhac(i, 5, &[])).collect();
        ds.extend((301..=302).map(|i| nhac(i, 5, &["x@b.vn", "y@b.vn"])));
        ds.extend((303..=304).map(|i| nhac(i, 5, &["Y@b.vn", "x@b.vn"])));
        ds.push(nhac(305, 5, &["rieng@b.vn"]));
        let kq = chia_email(&h, &ds);
        let mut co: Vec<_> = kq.iter().map(|(t, n)| (n.len(), t.len())).collect();
        co.sort();
        assert_eq!(co, [(1, 2), (4, 3), (300, 1)]);
    }

    #[test]
    fn email_tong_hop_xep_gan_het_han_truoc() {
        let ds = [nhac(1, -9, &[]), nhac(2, 8, &[]), nhac(3, 0, &[]), nhac(4, -1, &[])];
        let (t, c, h) = soan_tong_hop(&ds.iter().collect::<Vec<_>>());
        assert_eq!(t, "[Nhắc bảo lãnh] 4 thư cần chú ý, gần nhất hết hạn hôm nay");
        let vi_tri: Vec<_> = [3, 2, 4, 1].iter().map(|i| c.find(&format!("KH<{i}>")).unwrap()).collect();
        assert!(vi_tri.is_sorted());
        assert!(h.contains("KH&lt;1&gt;") && !h.contains("KH<") && !c.contains("thư khác"));

        // Quá 100 dòng thì cắt phần quá hạn trước.
        let ds: Vec<_> = (1..=130).map(|i| nhac(i, if i <= 90 { 5 } else { -5 }, &[])).collect();
        let (_, c, h) = soan_tong_hop(&ds.iter().collect::<Vec<_>>());
        assert_eq!((c.matches("KH<").count(), h.matches("KH&lt;").count()), (100, 100));
        assert!(c.contains("Chưa hết hạn (90 thư)") && c.contains("Đã quá hạn (40 thư)"));
        assert!(c.contains("Và 30 thư khác"));

        let ds: Vec<_> = (1..=4).map(|i| nhac(i, -i, &[])).collect();
        let (t, c, _) = soan_tong_hop(&ds.iter().collect::<Vec<_>>());
        assert!(t.ends_with("4 thư đã quá hạn") && !c.contains("Chưa hết hạn"));
        if let Ok(f) = std::env::var("XEM_EMAIL") {
            let ds: Vec<_> = (1..=9).map(|i| nhac(i, i - 4, &[])).collect();
            std::fs::write(f, soan_tong_hop(&ds.iter().collect::<Vec<_>>()).2).unwrap();
        }
    }

    #[test]
    fn noi_dung_theo_so_ngay() {
        let mut n = NhacDenHan {
            id: 1,
            so_lan_thu: 0,
            con_ngay: 3,
            bao_lanh: BaoLanh {
                khach_hang: "REICH <A&B>".into(),
                so_thu: "MD1".into(),
                gia_tri: 1158828509,
                ngay_het_han: "2027-01-20".into(),
                ..Default::default()
            },
        };
        let (t, c, h) = soan(&n);
        assert!(t.ends_with("còn 3 ngày là hết hạn"));
        assert!(c.contains("1,158,828,509") && c.contains("ngày 20 tháng 1 năm 2027"));
        assert!(h.contains("REICH &lt;A&amp;B&gt;"));
        n.con_ngay = 0;
        assert!(soan(&n).0.ends_with("hết hạn hôm nay"));
        n.con_ngay = -2;
        assert!(soan(&n).0.ends_with("đã quá hạn 2 ngày"));
    }

    #[test]
    fn email_trung_chi_nhan_mot_lan() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::khoi_tao(&c).unwrap();
        let mut h = crate::db::doc_cau_hinh(&c).unwrap();
        h.email_nhan = vec!["a@b.vn".into(), "c@d.vn".into()];
        let b = BaoLanh { emails: vec!["a@b.vn".into(), "C@D.vn".into(), "rieng@b.vn".into()], ..Default::default() };
        assert_eq!(nguoi_nhan(&h, &b), ["a@b.vn", "c@d.vn", "rieng@b.vn"]);
    }

    /// Cần mạng: cargo test -- --ignored. Chỉ bắt tay TLS, không đăng nhập.
    #[test]
    #[ignore]
    fn bat_tay_gmail() {
        for port in [587, 465] {
            assert!(ket_noi("smtp.gmail.com", port).unwrap().build().test_connection().unwrap());
        }
    }
}
