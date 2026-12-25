//! Nhập / xuất Excel theo mẫu "SỔ THEO DÕI THƯ BẢO LÃNH".

use crate::danh_muc::{self, DanhMuc};
use crate::db::{doc_ngay, loi, BaoLanh, KetQua, Nhac};
use calamine::{open_workbook_auto, Data, DataType, Reader};
use chrono::{Datelike, NaiveDate};
use rust_xlsxwriter::{
    ExcelDateTime, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

// ---------- Nhập ----------

#[derive(Serialize)]
pub struct KetQuaDoc {
    pub moi: Vec<BaoLanh>,
    pub trung: Vec<String>,
    pub loi: Vec<String>,
    /// Giá trị sẽ được thêm vào danh mục khi nhập, dạng "Loại bảo lãnh: BL dự thầu".
    pub gia_tri_moi: Vec<String>,
}

/// Bỏ dấu, viết thường, gộp khoảng trắng để so tiêu đề cột.
pub fn rut_gon(s: &str) -> String {
    let s: String = s
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == 'đ' || c == 'Đ' { 'd' } else { c })
        .collect();
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cot_cua(tieu_de: &str) -> Option<&'static str> {
    Some(match rut_gon(tieu_de).as_str() {
        "so hd" | "so hop dong" => "so_hd",
        "khach hang" => "khach_hang",
        "du an" => "du_an",
        "loai bao lanh" => "loai",
        "ngan hang phat hanh" | "ngan hang" => "ngan_hang",
        "so thu bao lanh" => "so_thu",
        "ngay phat hanh" => "phat_hanh",
        "gia tri" => "gia_tri",
        "ty le ky quy" | "ti le ky quy" => "ty_le",
        "ngay het han" => "het_han",
        "co phai gia han khong" => "gia_han",
        "ngay nhac gia han" => "nhac_gia_han",
        "ghi chu" => "ghi_chu",
        "email nhan them" => "emails",
        _ => return None,
    })
}

fn chuoi(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
        _ => d.to_string().trim().to_string(),
    }
}

fn ngay(d: &Data, dmy: bool) -> KetQua<Option<String>> {
    match d {
        Data::Empty => return Ok(None),
        Data::DateTime(_) | Data::DateTimeIso(_) | Data::Float(_) | Data::Int(_) => {
            if let Some(n) = d.as_date() {
                if (1990..2200).contains(&n.year()) {
                    return Ok(Some(n.to_string()));
                }
            }
        }
        _ => {
            let s = chuoi(d);
            if s.is_empty() {
                return Ok(None);
            }
            let p: Vec<u32> = s.split(['/', '-', '.']).filter_map(|x| x.trim().parse().ok()).collect();
            if let [a, b, c] = p[..] {
                let thu = if a > 31 {
                    vec![(a, b, c)]
                } else if dmy {
                    vec![(c, b, a), (c, a, b)]
                } else {
                    vec![(c, a, b), (c, b, a)]
                };
                for (y, m, d) in thu {
                    if (1990..2200).contains(&y) {
                        if let Some(n) = NaiveDate::from_ymd_opt(y as i32, m, d) {
                            return Ok(Some(n.to_string()));
                        }
                    }
                }
            }
        }
    }
    Err(format!("ngày \"{}\" không đọc được", chuoi(d)))
}

fn so_tien(d: &Data) -> KetQua<i64> {
    if let Data::Float(f) = d {
        return Ok(f.round() as i64);
    }
    let s = chuoi(d);
    if s.is_empty() || s == "-" {
        return Ok(0);
    }
    let so: String = s.chars().filter(|c| !",. \u{a0}₫đ".contains(*c)).collect();
    so.parse().map_err(|_| format!("giá trị \"{s}\" không phải là số"))
}

fn ty_le(d: &Data) -> KetQua<f64> {
    let s = chuoi(d);
    if s.is_empty() || s == "-" {
        return Ok(0.0);
    }
    let co_phan_tram = s.ends_with('%');
    let v: f64 = s
        .trim_end_matches('%')
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("tỷ lệ ký quỹ \"{s}\" không phải là số"))?;
    // Ô định dạng % của Excel lưu 10% thành 0.1.
    let v = if co_phan_tram || v > 1.0 { v } else { v * 100.0 };
    Ok((v * 1e6).round() / 1e6)
}

/// Khóa nhận biết trùng: số thư bảo lãnh, nếu trống thì ghép các thông tin chính.
fn khoa_trung(b: &BaoLanh) -> String {
    if b.so_thu.is_empty() {
        rut_gon(&format!("{}|{}|{}|{}|{}", b.so_hd, b.khach_hang, b.du_an, danh_muc::ten_da_chon(b, danh_muc::LOAI_BAO_LANH), b.ngay_het_han))
    } else {
        rut_gon(&b.so_thu).replace(' ', "")
    }
}

/// Ngày gõ dạng chữ thì thứ tự ngày/tháng tùy file: nếu có ô chỉ hiểu được theo một thứ tự
/// (ví dụ 1/20/2027) thì dùng thứ tự đó cho cả file, không thì theo cấu hình.
fn doan_dmy<'a>(o: impl Iterator<Item = &'a Data>, mac_dinh: bool) -> bool {
    let (mut co_dmy, mut co_mdy) = (false, false);
    for d in o {
        let Data::String(s) = d else { continue };
        let p: Vec<u32> = s.split(['/', '-', '.']).filter_map(|x| x.trim().parse().ok()).collect();
        if let [a, b, _] = p[..] {
            co_dmy |= (13..=31).contains(&a) && b <= 12;
            co_mdy |= a <= 12 && (13..=31).contains(&b);
        }
    }
    if co_dmy != co_mdy { co_dmy } else { mac_dinh }
}

pub fn doc(duong_dan: &str, da_co: &[BaoLanh], dinh_dang: &str, dm: &[DanhMuc]) -> KetQua<KetQuaDoc> {
    let mut wb = open_workbook_auto(duong_dan).map_err(|e| format!("Không mở được file Excel: {e}"))?;
    for ten in wb.sheet_names() {
        let Ok(vung) = wb.worksheet_range(&ten) else { continue };
        let dong_dau = vung.start().map_or(0, |s| s.0 as usize);
        // Dòng tiêu đề là dòng đầu tiên có cả "Số HĐ" và "Ngày hết hạn".
        let mut cot: HashMap<&str, usize> = HashMap::new();
        let mut bat_dau = 0;
        for (i, r) in vung.rows().enumerate().take(50) {
            cot = r
                .iter()
                .enumerate()
                .filter_map(|(j, o)| cot_cua(&chuoi(o)).map(|k| (k, j)))
                .collect();
            if cot.contains_key("so_hd") && cot.contains_key("het_han") {
                // Tiêu đề gộp hai dòng (như Ghi chú trong file xuất) có chữ nằm ở dòng trên.
                if let Some(tren) = i.checked_sub(1).and_then(|t| vung.rows().nth(t)) {
                    for (j, o) in tren.iter().enumerate().filter(|(j, _)| chuoi(&r[*j]).is_empty()) {
                        if let Some(k) = cot_cua(&chuoi(o)) {
                            cot.entry(k).or_insert(j);
                        }
                    }
                }
                bat_dau = i + 1;
                break;
            }
        }
        if bat_dau == 0 {
            continue;
        }

        let cot_ngay: Vec<usize> = ["phat_hanh", "het_han", "nhac_gia_han"].iter().filter_map(|k| cot.get(k).copied()).collect();
        let dmy = doan_dmy(
            vung.rows().skip(bat_dau).flat_map(|r| cot_ngay.iter().filter_map(move |j| r.get(*j))),
            dinh_dang != "mdy",
        );
        let mut kq = KetQuaDoc { moi: vec![], trung: vec![], loi: vec![], gia_tri_moi: vec![] };
        let mut khoa: HashSet<String> = da_co.iter().map(khoa_trung).collect();
        for (i, r) in vung.rows().enumerate().skip(bat_dau) {
            let o = |k: &str| cot.get(k).and_then(|j| r.get(*j)).unwrap_or(&Data::Empty);
            // Dòng "A | 1 | 2 | 3=1*2" và dòng chỉ có STT đều không có các ô này.
            if ["so_hd", "khach_hang", "du_an", "so_thu", "het_han"].iter().all(|k| chuoi(o(k)).is_empty()) {
                continue;
            }
            let so_dong = dong_dau + i + 1;
            let b = (|| -> KetQua<BaoLanh> {
                let mut b = BaoLanh {
                    so_hd: chuoi(o("so_hd")),
                    khach_hang: chuoi(o("khach_hang")),
                    du_an: chuoi(o("du_an")),
                    ngan_hang: chuoi(o("ngan_hang")),
                    so_thu: chuoi(o("so_thu")),
                    ngay_phat_hanh: ngay(o("phat_hanh"), dmy)?,
                    gia_tri: so_tien(o("gia_tri"))?,
                    ty_le_ky_quy: ty_le(o("ty_le"))?,
                    ngay_het_han: ngay(o("het_han"), dmy)?.ok_or("thiếu ngày hết hạn")?,
                    can_gia_han: !matches!(rut_gon(&chuoi(o("gia_han"))).as_str(), "" | "khong" | "0" | "false" | "no"),
                    // Cột này trở thành một lần nhắc lúc 9h trong lịch nhắc.
                    nhac: ngay(o("nhac_gia_han"), dmy)?
                        .map(|d| Nhac { thoi_diem: format!("{d}T09:00"), ..Default::default() })
                        .into_iter()
                        .collect(),
                    ghi_chu: chuoi(o("ghi_chu")),
                    emails: chuoi(o("emails"))
                        .split([',', ';', ' ', '\n'])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    ..Default::default()
                };
                if b.gia_tri < 0 {
                    return Err("giá trị bị âm".into());
                }
                if !(0.0..=100.0).contains(&b.ty_le_ky_quy) {
                    return Err("tỷ lệ ký quỹ phải từ 0 đến 100%".into());
                }
                for e in &b.emails {
                    crate::mail::kiem_tra_email(e)?;
                }
                crate::db::kiem_tra_ghi_chu(&b.ghi_chu)?;
                danh_muc::khop_excel(dm, danh_muc::LOAI_BAO_LANH, &chuoi(o("loai")), &mut b)?;
                Ok(b)
            })();
            match b {
                Err(e) => kq.loi.push(format!("Dòng {so_dong}: {e}")),
                Ok(b) if !khoa.insert(khoa_trung(&b)) => {
                    kq.trung.push(format!("Dòng {so_dong}: {}", crate::mail::ten_ngan(&b)))
                }
                Ok(b) => kq.moi.push(b),
            }
        }
        kq.gia_tri_moi = danh_muc::gia_tri_moi(&kq.moi)
            .into_iter()
            .map(|(k, v)| format!("{}: {v}", danh_muc::ten_danh_muc(&k)))
            .collect();
        return Ok(kq);
    }
    Err("Không tìm thấy dòng tiêu đề có cột \"Số HĐ\" và \"Ngày hết hạn\" trong file".into())
}

// ---------- Xuất ----------

pub fn xuat(duong_dan: &str, ds: &[BaoLanh], dinh_dang: &str) -> KetQua<()> {
    let mut wb = Workbook::new();
    ghi_trang(wb.add_worksheet(), ds, dinh_dang).map_err(loi)?;
    wb.save(duong_dan)
        .map_err(|e| format!("Không ghi được file (file có đang mở trong Excel không?): {e}"))
}

fn ghi_trang(ws: &mut Worksheet, ds: &[BaoLanh], dinh_dang: &str) -> Result<(), XlsxError> {
    let chu = Format::new().set_font_name("Times New Roman").set_font_size(12);
    let o = chu
        .clone()
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_text_wrap();
    let dau = o.clone().set_bold().set_background_color(0xD8E4BC);
    let xanh = o.clone().set_bold().set_background_color(0x8DB4E2).set_font_color(0xFF0000);
    let o_so = o.clone().set_num_format("#,##0").set_align(FormatAlign::Right);
    let o_trai = o.clone().set_align(FormatAlign::Left);
    let o_pt = o.clone().set_num_format("0.0%");
    let o_ngay = o.clone().set_num_format(match dinh_dang {
        "mdy" => "m/d/yyyy",
        "ymd" => "yyyy-mm-dd",
        _ => "dd/mm/yyyy",
    });

    ws.set_name("Sổ theo dõi")?;
    let rong = [5, 20, 15, 15, 15, 15, 16, 13, 17, 10, 16, 13, 14, 13, 40];
    for (i, w) in rong.iter().enumerate() {
        ws.set_column_width(i as u16, *w as f64)?;
    }
    let tieu_de = chu.clone().set_bold().set_font_size(20).set_align(FormatAlign::Center);
    ws.merge_range(1, 0, 1, 14, "SỔ THEO DÕI THƯ BẢO LÃNH", &tieu_de)?;
    ws.set_row_height(1, 28)?;

    ws.merge_range(3, 0, 4, 0, "STT", &dau)?;
    ws.merge_range(3, 1, 3, 3, "Thông tin HĐ làm bảo lãnh", &dau)?;
    ws.merge_range(3, 4, 3, 10, "Thông tin thư bảo lãnh phát hành", &dau)?;
    ws.merge_range(3, 11, 3, 13, "Thông tin gia hạn", &dau)?;
    ws.merge_range(3, 14, 4, 14, "Ghi chú", &dau)?;
    ws.set_row_height(3, 28)?;
    ws.set_row_height(4, 36)?;
    let cot = [
        "Số HĐ", "Khách hàng", "Dự án", "Loại bảo lãnh", "Ngân hàng phát hành", "Số thư bảo lãnh",
        "Ngày phát hành", "Giá trị", "Tỷ lệ ký quỹ", "Số tiền ký quỹ", "Ngày hết hạn",
        "Có phải gia hạn không", "Ngày nhắc gia hạn",
    ];
    for (i, t) in cot.iter().enumerate() {
        ws.write_with_format(4, i as u16 + 1, *t, &dau)?;
    }
    for c in 0..15u16 {
        let t = match c {
            0 => "A",
            8 => "1",
            9 => "2",
            10 => "3=1*2",
            _ => "",
        };
        ws.write_with_format(5, c, t, &xanh)?;
    }
    ws.set_freeze_panes(6, 0)?;

    for (i, b) in ds.iter().enumerate() {
        let r = i as u32 + 6;
        ws.write_with_format(r, 0, i as u32 + 1, &o)?;
        let loai = danh_muc::ten_da_chon(b, danh_muc::LOAI_BAO_LANH);
        let chuoi = [&b.so_hd, &b.khach_hang, &b.du_an, &loai, &b.ngan_hang, &b.so_thu];
        for (j, s) in chuoi.iter().enumerate() {
            ws.write_with_format(r, j as u16 + 1, s.as_str(), &o)?;
        }
        for (c, d) in [
            (7, b.ngay_phat_hanh.as_deref()),
            (11, Some(b.ngay_het_han.as_str())),
            (13, b.ngay_nhac_gia_han.as_deref()),
        ] {
            match d.and_then(|d| doc_ngay(d).ok()) {
                Some(d) => {
                    let e = ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)?;
                    ws.write_with_format(r, c, &e, &o_ngay)?;
                }
                None => {
                    ws.write_blank(r, c, &o_ngay)?;
                }
            }
        }
        ws.write_with_format(r, 8, b.gia_tri as f64, &o_so)?;
        ws.write_with_format(r, 9, b.ty_le_ky_quy / 100.0, &o_pt)?;
        let ky_quy = (b.gia_tri as f64 * b.ty_le_ky_quy / 100.0).round();
        let ct = Formula::new(format!("=ROUND(I{0}*J{0},0)", r + 1)).set_result(ky_quy.to_string());
        ws.write_with_format(r, 10, ct, &o_so)?;
        ws.write_with_format(r, 12, if b.can_gia_han { "x" } else { "" }, &o)?;
        ws.write_with_format(r, 14, b.ghi_chu.as_str(), &o_trai)?;
    }

    if !ds.is_empty() {
        // Chữ "Tổng" nằm ở cột STT nên khi nhập lại, dòng này được bỏ qua như dòng trống.
        let r = ds.len() as u32 + 6;
        let dau_so = dau.clone().set_num_format("#,##0").set_align(FormatAlign::Right);
        ws.merge_range(r, 0, r, 7, "Tổng", &dau)?;
        for c in 9..15 {
            ws.write_blank(r, c, &dau)?;
        }
        let gia_tri: i64 = ds.iter().map(|b| b.gia_tri).sum();
        let ky_quy: f64 = ds.iter().map(|b| (b.gia_tri as f64 * b.ty_le_ky_quy / 100.0).round()).sum();
        for (c, cot, tong) in [(8, 'I', gia_tri.to_string()), (10, 'K', ky_quy.to_string())] {
            let ct = Formula::new(format!("=SUM({cot}7:{cot}{r})")).set_result(tong);
            ws.write_with_format(r, c, ct, &dau_so)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xuat_roi_nhap_lai() {
        let b = BaoLanh {
            so_hd: "2309/2026/250810/REICH-PHGVN".into(),
            khach_hang: "REICH".into(),
            du_an: "Masterise".into(),
            danh_muc: [(danh_muc::LOAI_BAO_LANH.to_string(), vec![danh_muc::DaChon { id: 1, ten: "BL tạm ứng".into() }])].into(),
            ngan_hang: "Techcombank".into(),
            so_thu: "MD2627831144".into(),
            ngay_phat_hanh: Some("2026-10-05".into()),
            gia_tri: 1158828509,
            ty_le_ky_quy: 7.5,
            ngay_het_han: "2027-01-20".into(),
            can_gia_han: true,
            ngay_nhac_gia_han: Some("2027-01-11".into()),
            ghi_chu: "Gọi ngân hàng\nhỏi chị Lan".into(),
            emails: vec!["a@b.vn".into(), "c@d.vn".into()],
            ..Default::default()
        };
        let mut b2 = b.clone();
        b2.so_thu = String::new();
        b2.ngay_phat_hanh = None;
        b2.can_gia_han = false;
        b2.ghi_chu = String::new();
        let f = std::env::temp_dir().join(format!("tbl_test_{}.xlsx", std::process::id()));
        let p = f.to_str().unwrap();
        xuat(p, &[b.clone(), b2.clone()], "dmy").unwrap();
        // Dòng tổng ngay dưới thư cuối, đúng cột Giá trị và Số tiền ký quỹ.
        let vung = open_workbook_auto(p).unwrap().worksheet_range("Sổ theo dõi").unwrap();
        let so = |r, c| so_tien(vung.get_value((r, c)).unwrap()).unwrap();
        assert_eq!(chuoi(vung.get_value((8, 0)).unwrap()), "Tổng");
        assert_eq!((so(8, 8), so(8, 10)), (so(6, 8) + so(7, 8), so(6, 10) + so(7, 10)));
        assert_eq!((so(8, 8), so(8, 10)), (2317657018, 173824276));
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::khoi_tao(&c).unwrap();
        let dm = danh_muc::tat_ca(&c, false).unwrap();
        let k = doc(p, &[], "dmy", &dm).unwrap();
        let mut muon = vec![b.clone(), b2];
        for m in &mut muon {
            m.ngay_nhac_gia_han = None;
            // File xuất không có email nhận thêm.
            m.emails = vec![];
            m.nhac = vec![Nhac { thoi_diem: "2027-01-11T09:00".into(), ..Default::default() }];
        }
        assert!(k.loi.is_empty(), "{:?}", k.loi);
        assert_eq!(format!("{:?}", k.moi), format!("{muon:?}"));
        assert_eq!(doc(p, &[b], "dmy", &[]).unwrap().trung.len(), 1);
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn khong_co_cot_ghi_chu_van_nhap() {
        let mut wb = Workbook::new();
        let w = wb.add_worksheet();
        for (c, t) in ["Số HĐ", "Ngày hết hạn"].iter().enumerate() {
            w.write(0, c as u16, *t).unwrap();
        }
        w.write(1, 0, "HD1").unwrap();
        w.write(1, 1, "20/01/2027").unwrap();
        let f = std::env::temp_dir().join(format!("tbl_khong_ghi_chu_{}.xlsx", std::process::id()));
        wb.save(&f).unwrap();
        let k = doc(f.to_str().unwrap(), &[], "dmy", &[]).unwrap();
        std::fs::remove_file(f).unwrap();
        assert!(k.loi.is_empty(), "{:?}", k.loi);
        assert_eq!((k.moi.len(), k.moi[0].ghi_chu.as_str()), (1, ""));
    }

    #[test]
    fn ghi_chu_qua_dai_chi_bo_dong_do() {
        let mut wb = Workbook::new();
        let w = wb.add_worksheet();
        for (c, t) in ["Số HĐ", "Ngày hết hạn", "Ghi chú"].iter().enumerate() {
            w.write(0, c as u16, *t).unwrap();
        }
        for (r, n) in [(1, 1000), (2, 1001)] {
            w.write(r, 0, format!("HD{r}")).unwrap();
            w.write(r, 1, "20/01/2027").unwrap();
            w.write(r, 2, "ữ".repeat(n)).unwrap();
        }
        let f = std::env::temp_dir().join(format!("tbl_ghi_chu_{}.xlsx", std::process::id()));
        wb.save(&f).unwrap();
        let k = doc(f.to_str().unwrap(), &[], "dmy", &[]).unwrap();
        std::fs::remove_file(f).unwrap();
        assert_eq!((k.moi.len(), k.moi[0].so_hd.as_str()), (1, "HD1"));
        assert!(k.loi.len() == 1 && k.loi[0].starts_with("Dòng 3:"), "{:?}", k.loi);
    }

    #[test]
    fn doc_o_dang_chu() {
        let s = |x: &str| Data::String(x.into());
        assert_eq!(ngay(&s("10/5/2026"), false).unwrap().unwrap(), "2026-10-05");
        assert_eq!(ngay(&s("10/5/2026"), true).unwrap().unwrap(), "2026-05-10");
        assert_eq!(ngay(&s("20/1/2027"), false).unwrap().unwrap(), "2027-01-20");
        assert_eq!(ngay(&s("2027-01-20"), true).unwrap().unwrap(), "2027-01-20");
        assert!(!doan_dmy([s("10/5/2026"), s("1/20/2027")].iter(), true));
        assert!(doan_dmy([s("10/5/2026"), s("20/1/2027")].iter(), false));
        assert!(doan_dmy([s("10/5/2026")].iter(), true));
        assert!(ngay(&s("abc"), false).is_err());
        assert_eq!(so_tien(&s("1,158,828,509")).unwrap(), 1158828509);
        assert_eq!(ty_le(&s("10%")).unwrap(), 10.0);
        assert_eq!(ty_le(&Data::Float(0.1)).unwrap(), 10.0);
    }
}
