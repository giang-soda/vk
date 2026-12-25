//! Excel import and export, following the "SỔ THEO DÕI THƯ BẢO LÃNH" template.

use crate::category::{self, Category};
use crate::db::{parse_date, err_str, Guarantee, AppResult, Reminder, DATETIME_FORMAT};
use calamine::{open_workbook_auto, Data, DataType, Reader};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use rust_xlsxwriter::{
    ExcelDateTime, Format, FormatAlign, FormatBorder, Formula, Workbook, Worksheet, XlsxError,
};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

// ---------- Import ----------

#[derive(Serialize)]
pub struct ImportPreview {
    pub new_guarantees: Vec<Guarantee>,
    pub duplicates: Vec<String>,
    pub errors: Vec<String>,
    /// Values that will be added to a category on import, as "Loại bảo lãnh: BL dự thầu".
    pub new_values: Vec<String>,
}

/// Removes accents, lowercases and collapses spaces, to compare column titles.
pub fn simplify(s: &str) -> String {
    let s: String = s
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .map(|c| if c == 'đ' || c == 'Đ' { 'd' } else { c })
        .collect();
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn column_key(title: &str) -> Option<&'static str> {
    Some(match simplify(title).as_str() {
        "so hd" | "so hop dong" => "contract_no",
        "khach hang" => "customer",
        "du an" => "project",
        "loai bao lanh" => "guarantee_type",
        "ngan hang phat hanh" | "ngan hang" => "bank",
        "so thu bao lanh" => "guarantee_no",
        "ngay phat hanh" => "issue_date",
        "gia tri" => "amount",
        "ty le ky quy" | "ti le ky quy" => "deposit_rate",
        "ngay het han" => "expiry_date",
        "co phai gia han khong" => "needs_renewal",
        "ngay nhac gia han" => "next_reminder",
        "ghi chu" => "note",
        // Exported files append the date format: "Lịch nhắc thêm (ngày/tháng/năm giờ:phút)".
        t if t.starts_with("lich nhac them") => "extra_reminders",
        "email nhan them" => "emails",
        _ => return None,
    })
}

fn cell_text(d: &Data) -> String {
    match d {
        Data::Empty | Data::Error(_) => String::new(),
        Data::Float(f) if f.fract() == 0.0 => format!("{f:.0}"),
        _ => d.to_string().trim().to_string(),
    }
}

fn read_date(d: &Data, dmy: bool) -> AppResult<Option<String>> {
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
            let s = cell_text(d);
            if s.is_empty() {
                return Ok(None);
            }
            let p: Vec<u32> = s.split(['/', '-', '.']).filter_map(|x| x.trim().parse().ok()).collect();
            if let [a, b, c] = p[..] {
                let candidates = if a > 31 {
                    vec![(a, b, c)]
                } else if dmy {
                    vec![(c, b, a), (c, a, b)]
                } else {
                    vec![(c, a, b), (c, b, a)]
                };
                for (y, m, d) in candidates {
                    if (1990..2200).contains(&y) {
                        if let Some(n) = NaiveDate::from_ymd_opt(y as i32, m, d) {
                            return Ok(Some(n.to_string()));
                        }
                    }
                }
            }
        }
    }
    Err(format!("ngày \"{}\" không đọc được", cell_text(d)))
}

/// Splits off a trailing time, for example "10/01/2027 08:30". The second part is None without a time.
fn split_time(s: &str) -> (String, Option<String>) {
    // "2027-01-10T08:30"
    let s = s.trim().replacen('T', " ", 1);
    match s.rsplit_once(char::is_whitespace) {
        Some((d, g)) if g.contains(':') => (d.trim().into(), Some(g.into())),
        _ => (s, None),
    }
}

/// One reminder in an Excel cell, formatted like `remind_at`. A date alone means 09:00.
fn read_remind_at(d: &Data, dmy: bool) -> AppResult<Option<String>> {
    const DEFAULT_TIME: &str = "09:00";
    if let Data::DateTime(_) | Data::DateTimeIso(_) | Data::Float(_) | Data::Int(_) = d {
        // Excel stores times as fractions, so round to the minute. Date-only cells have time 00:00.
        if let Some(t) = d.as_datetime().map(|t| t + Duration::seconds(30)) {
            if (1990..2200).contains(&t.year()) && (t.hour(), t.minute()) != (0, 0) {
                return Ok(Some(t.format(DATETIME_FORMAT).to_string()));
            }
        }
        return Ok(read_date(d, dmy)?.map(|d| format!("{d}T{DEFAULT_TIME}")));
    }
    let (n, g) = split_time(&cell_text(d));
    let invalid = || format!("lịch nhắc \"{}\" không đọc được", cell_text(d));
    let Some(n) = read_date(&Data::String(n), dmy).map_err(|_| invalid())? else { return Ok(None) };
    let g = g.unwrap_or_else(|| DEFAULT_TIME.into());
    let t = ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S"]
        .iter()
        .find_map(|k| NaiveDateTime::parse_from_str(&format!("{n} {g}"), k).ok())
        .ok_or_else(invalid)?;
    Ok(Some(t.format(DATETIME_FORMAT).to_string()))
}

/// A cell with several reminders separated by semicolons.
fn read_remind_ats(d: &Data, dmy: bool) -> AppResult<Vec<String>> {
    let Data::String(s) = d else { return Ok(read_remind_at(d, dmy)?.into_iter().collect()) };
    s.split([';', '\n']).filter_map(|x| read_remind_at(&Data::String(x.into()), dmy).transpose()).collect()
}

fn read_amount(d: &Data) -> AppResult<i64> {
    if let Data::Float(f) = d {
        return Ok(f.round() as i64);
    }
    let s = cell_text(d);
    if s.is_empty() || s == "-" {
        return Ok(0);
    }
    let digits: String = s.chars().filter(|c| !",. \u{a0}₫đ".contains(*c)).collect();
    digits.parse().map_err(|_| format!("giá trị \"{s}\" không phải là số"))
}

fn read_rate(d: &Data) -> AppResult<f64> {
    let s = cell_text(d);
    if s.is_empty() || s == "-" {
        return Ok(0.0);
    }
    let has_percent = s.ends_with('%');
    let v: f64 = s
        .trim_end_matches('%')
        .trim()
        .replace(',', ".")
        .parse()
        .map_err(|_| format!("tỷ lệ ký quỹ \"{s}\" không phải là số"))?;
    // Cells formatted as % store 10% as 0.1.
    let v = if has_percent || v > 1.0 { v } else { v * 100.0 };
    Ok((v * 1e6).round() / 1e6)
}

/// Key to detect duplicates: the guarantee number or, if blank, the main fields combined.
fn duplicate_key(b: &Guarantee) -> String {
    if b.guarantee_no.is_empty() {
        simplify(&format!("{}|{}|{}|{}|{}", b.contract_no, b.customer, b.project, category::selected_names(b, category::GUARANTEE_TYPE), b.expiry_date))
    } else {
        simplify(&b.guarantee_no).replace(' ', "")
    }
}

/// For dates typed as text the day/month order depends on the file: if some cell only makes sense in
/// one order (such as 1/20/2027), use it for the whole file, otherwise follow the settings.
fn guess_dmy<'a>(cell: impl Iterator<Item = &'a Data>, default_dmy: bool) -> bool {
    let (mut seen_dmy, mut seen_mdy) = (false, false);
    for d in cell {
        let Data::String(s) = d else { continue };
        for s in s.split([';', '\n']) {
            let p: Vec<u32> = split_time(s).0.split(['/', '-', '.']).filter_map(|x| x.trim().parse().ok()).collect();
            if let [a, b, _] = p[..] {
                seen_dmy |= (13..=31).contains(&a) && b <= 12;
                seen_mdy |= a <= 12 && (13..=31).contains(&b);
            }
        }
    }
    if seen_dmy != seen_mdy { seen_dmy } else { default_dmy }
}

pub fn read(path: &str, existing: &[Guarantee], date_format: &str, catalog: &[Category]) -> AppResult<ImportPreview> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Không mở được file Excel: {e}"))?;
    for sheet_name in wb.sheet_names() {
        let Ok(range) = wb.worksheet_range(&sheet_name) else { continue };
        let first_row = range.start().map_or(0, |s| s.0 as usize);
        // The header is the first row with both "Số HĐ" and "Ngày hết hạn".
        let mut columns: HashMap<&str, usize> = HashMap::new();
        let mut data_start = 0;
        for (i, r) in range.rows().enumerate().take(50) {
            columns = r
                .iter()
                .enumerate()
                .filter_map(|(j, cell)| column_key(&cell_text(cell)).map(|k| (k, j)))
                .collect();
            if columns.contains_key("contract_no") && columns.contains_key("expiry_date") {
                // Titles merged over two rows (like Ghi chú in exported files) have their text in the row above.
                if let Some(above) = i.checked_sub(1).and_then(|t| range.rows().nth(t)) {
                    for (j, cell) in above.iter().enumerate().filter(|(j, _)| cell_text(&r[*j]).is_empty()) {
                        if let Some(k) = column_key(&cell_text(cell)) {
                            columns.entry(k).or_insert(j);
                        }
                    }
                }
                data_start = i + 1;
                break;
            }
        }
        if data_start == 0 {
            continue;
        }

        let date_columns: Vec<usize> = ["issue_date", "expiry_date", "next_reminder", "extra_reminders"].iter().filter_map(|k| columns.get(k).copied()).collect();
        let dmy = guess_dmy(
            range.rows().skip(data_start).flat_map(|r| date_columns.iter().filter_map(move |j| r.get(*j))),
            date_format != "mdy",
        );
        // The title in exported files states the date format, which is safer than guessing.
        let extra_dmy = columns
            .get("extra_reminders")
            .and_then(|j| {
                let cell = range.rows().take(data_start).filter_map(|r| r.get(*j)).map(|cell| simplify(&cell_text(cell)));
                cell.into_iter().find_map(|t| {
                    if t.contains("ngay/thang") {
                        Some(true)
                    } else {
                        t.contains("thang/ngay").then_some(false)
                    }
                })
            })
            .unwrap_or(dmy);
        let mut result = ImportPreview { new_guarantees: vec![], duplicates: vec![], errors: vec![], new_values: vec![] };
        let mut seen_keys: HashSet<String> = existing.iter().map(duplicate_key).collect();
        for (i, r) in range.rows().enumerate().skip(data_start) {
            let cell = |k: &str| columns.get(k).and_then(|j| r.get(*j)).unwrap_or(&Data::Empty);
            // The "A | 1 | 2 | 3=1*2" row and rows with only a sequence number have none of these cells.
            if ["contract_no", "customer", "project", "guarantee_no", "expiry_date"].iter().all(|k| cell_text(cell(k)).is_empty()) {
                continue;
            }
            let line_no = first_row + i + 1;
            let b = (|| -> AppResult<Guarantee> {
                let reminders: BTreeSet<String> = read_remind_at(cell("next_reminder"), dmy)?
                    .into_iter()
                    .chain(read_remind_ats(cell("extra_reminders"), extra_dmy)?)
                    .collect();
                let mut b = Guarantee {
                    contract_no: cell_text(cell("contract_no")),
                    customer: cell_text(cell("customer")),
                    project: cell_text(cell("project")),
                    bank: cell_text(cell("bank")),
                    guarantee_no: cell_text(cell("guarantee_no")),
                    issue_date: read_date(cell("issue_date"), dmy)?,
                    amount: read_amount(cell("amount"))?,
                    deposit_rate: read_rate(cell("deposit_rate"))?,
                    expiry_date: read_date(cell("expiry_date"), dmy)?.ok_or("thiếu ngày hết hạn")?,
                    needs_renewal: !matches!(simplify(&cell_text(cell("needs_renewal"))).as_str(), "" | "khong" | "0" | "false" | "no"),
                    reminders: reminders.into_iter().map(|remind_at| Reminder { remind_at, ..Default::default() }).collect(),
                    note: cell_text(cell("note")),
                    emails: cell_text(cell("emails"))
                        .split([',', ';', ' ', '\n'])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect(),
                    ..Default::default()
                };
                if b.amount < 0 {
                    return Err("giá trị bị âm".into());
                }
                if !(0.0..=100.0).contains(&b.deposit_rate) {
                    return Err("tỷ lệ ký quỹ phải từ 0 đến 100%".into());
                }
                for e in &b.emails {
                    crate::mail::validate_email(e)?;
                }
                crate::db::validate_note(&b.note)?;
                category::match_excel(catalog, category::GUARANTEE_TYPE, &cell_text(cell("guarantee_type")), &mut b)?;
                Ok(b)
            })();
            match b {
                Err(e) => result.errors.push(format!("Dòng {line_no}: {e}")),
                Ok(b) if !seen_keys.insert(duplicate_key(&b)) => {
                    result.duplicates.push(format!("Dòng {line_no}: {}", crate::mail::short_name(&b)))
                }
                Ok(b) => result.new_guarantees.push(b),
            }
        }
        result.new_values = category::new_values(&result.new_guarantees)
            .into_iter()
            .map(|(k, v)| format!("{}: {v}", category::category_name(&k)))
            .collect();
        return Ok(result);
    }
    Err("Không tìm thấy dòng tiêu đề có cột \"Số HĐ\" và \"Ngày hết hạn\" trong file".into())
}

// ---------- Export ----------

pub fn export(path: &str, list: &[Guarantee], date_format: &str) -> AppResult<()> {
    let mut wb = Workbook::new();
    write_sheet(wb.add_worksheet(), list, date_format).map_err(err_str)?;
    wb.save(path)
        .map_err(|e| format!("Không ghi được file (file có đang mở trong Excel không?): {e}"))
}

fn write_sheet(ws: &mut Worksheet, list: &[Guarantee], date_format: &str) -> Result<(), XlsxError> {
    let base = Format::new().set_font_name("Times New Roman").set_font_size(12);
    let cell = base
        .clone()
        .set_border(FormatBorder::Thin)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_text_wrap();
    let header = cell.clone().set_bold().set_background_color(0xD8E4BC);
    let sub_header = cell.clone().set_bold().set_background_color(0x8DB4E2).set_font_color(0xFF0000);
    let amount_cell = cell.clone().set_num_format("#,##0").set_align(FormatAlign::Right);
    let left_cell = cell.clone().set_align(FormatAlign::Left);
    let percent_cell = cell.clone().set_num_format("0.0%");
    // Date format of Excel cells, of the text in "Lịch nhắc thêm", and its label in that column's title.
    let (date_pattern, text_pattern, pattern_label) = match date_format {
        "mdy" => ("m/d/yyyy", "%-m/%-d/%Y %H:%M", "tháng/ngày/năm"),
        "ymd" => ("yyyy-mm-dd", "%Y-%m-%d %H:%M", "năm-tháng-ngày"),
        _ => ("dd/mm/yyyy", "%d/%m/%Y %H:%M", "ngày/tháng/năm"),
    };
    let date_cell = cell.clone().set_num_format(date_pattern);
    let datetime_cell = cell.clone().set_num_format(format!("{date_pattern} hh:mm"));
    let parse_datetime = |s: &str| NaiveDateTime::parse_from_str(s, DATETIME_FORMAT).ok();

    ws.set_name("Sổ theo dõi")?;
    let widths = [5, 20, 15, 15, 15, 15, 16, 13, 17, 10, 16, 13, 14, 18, 40, 26, 30];
    for (i, w) in widths.iter().enumerate() {
        ws.set_column_width(i as u16, *w as f64)?;
    }
    let title = base.clone().set_bold().set_font_size(20).set_align(FormatAlign::Center);
    ws.merge_range(1, 0, 1, 16, "SỔ THEO DÕI THƯ BẢO LÃNH", &title)?;
    ws.set_row_height(1, 28)?;

    ws.merge_range(3, 0, 4, 0, "STT", &header)?;
    ws.merge_range(3, 1, 3, 3, "Thông tin HĐ làm bảo lãnh", &header)?;
    ws.merge_range(3, 4, 3, 10, "Thông tin thư bảo lãnh phát hành", &header)?;
    ws.merge_range(3, 11, 3, 13, "Thông tin gia hạn", &header)?;
    ws.merge_range(3, 14, 4, 14, "Ghi chú", &header)?;
    ws.merge_range(3, 15, 4, 15, &format!("Lịch nhắc thêm ({pattern_label} giờ:phút)"), &header)?;
    ws.merge_range(3, 16, 4, 16, "Email nhận thêm", &header)?;
    ws.set_row_height(3, 28)?;
    ws.set_row_height(4, 36)?;
    let columns = [
        "Số HĐ", "Khách hàng", "Dự án", "Loại bảo lãnh", "Ngân hàng phát hành", "Số thư bảo lãnh",
        "Ngày phát hành", "Giá trị", "Tỷ lệ ký quỹ", "Số tiền ký quỹ", "Ngày hết hạn",
        "Có phải gia hạn không", "Ngày nhắc gia hạn",
    ];
    for (i, t) in columns.iter().enumerate() {
        ws.write_with_format(4, i as u16 + 1, *t, &header)?;
    }
    for c in 0..17u16 {
        let t = match c {
            0 => "A",
            8 => "1",
            9 => "2",
            10 => "3=1*2",
            _ => "",
        };
        ws.write_with_format(5, c, t, &sub_header)?;
    }
    ws.set_freeze_panes(6, 0)?;

    for (i, b) in list.iter().enumerate() {
        let r = i as u32 + 6;
        ws.write_with_format(r, 0, i as u32 + 1, &cell)?;
        let type_name = category::selected_names(b, category::GUARANTEE_TYPE);
        let texts = [&b.contract_no, &b.customer, &b.project, &type_name, &b.bank, &b.guarantee_no];
        for (j, s) in texts.iter().enumerate() {
            ws.write_with_format(r, j as u16 + 1, s.as_str(), &cell)?;
        }
        for (c, d) in [
            (7, b.issue_date.as_deref()),
            (11, Some(b.expiry_date.as_str())),
        ] {
            match d.and_then(|d| parse_date(d).ok()) {
                Some(d) => {
                    let e = ExcelDateTime::from_ymd(d.year() as u16, d.month() as u8, d.day() as u8)?;
                    ws.write_with_format(r, c, &e, &date_cell)?;
                }
                None => {
                    ws.write_blank(r, c, &date_cell)?;
                }
            }
        }
        let next_at = b.next_reminder_at.as_deref();
        match next_at.and_then(parse_datetime) {
            // A 00:00 datetime cell looks just like a date-only cell, so write it as text to import the right
            // time, in year-month-day order so that any machine reads it correctly.
            Some(t) if (t.hour(), t.minute()) == (0, 0) => {
                ws.write_with_format(r, 13, t.format("%Y-%m-%d %H:%M").to_string(), &cell)?;
            }
            Some(t) => {
                let e = ExcelDateTime::from_ymd(t.year() as u16, t.month() as u8, t.day() as u8)?
                    .and_hms(t.hour() as u16, t.minute() as u8, 0)?;
                ws.write_with_format(r, 13, &e, &datetime_cell)?;
            }
            None => {
                ws.write_blank(r, 13, &datetime_cell)?;
            }
        }
        let extra: Vec<String> = b
            .reminders
            .iter()
            .map(|n| n.remind_at.as_str())
            .filter(|t| Some(*t) != next_at)
            .filter_map(parse_datetime)
            .map(|t| t.format(text_pattern).to_string())
            .collect();
        ws.write_with_format(r, 15, extra.join("; "), &left_cell)?;
        ws.write_with_format(r, 16, b.emails.join("; "), &left_cell)?;
        ws.write_with_format(r, 8, b.amount as f64, &amount_cell)?;
        ws.write_with_format(r, 9, b.deposit_rate / 100.0, &percent_cell)?;
        let deposit = (b.amount as f64 * b.deposit_rate / 100.0).round();
        let formula = Formula::new(format!("=ROUND(I{0}*J{0},0)", r + 1)).set_result(deposit.to_string());
        ws.write_with_format(r, 10, formula, &amount_cell)?;
        ws.write_with_format(r, 12, if b.needs_renewal { "x" } else { "" }, &cell)?;
        ws.write_with_format(r, 14, b.note.as_str(), &left_cell)?;
    }

    if !list.is_empty() {
        // "Tổng" is in the STT column, so importing the file again skips this row like a blank one.
        let r = list.len() as u32 + 6;
        let total_cell = header.clone().set_num_format("#,##0").set_align(FormatAlign::Right);
        ws.merge_range(r, 0, r, 7, "Tổng", &header)?;
        for c in 9..17 {
            ws.write_blank(r, c, &header)?;
        }
        let amount: i64 = list.iter().map(|b| b.amount).sum();
        let deposit: f64 = list.iter().map(|b| (b.amount as f64 * b.deposit_rate / 100.0).round()).sum();
        for (c, column, total) in [(8, 'I', amount.to_string()), (10, 'K', deposit.to_string())] {
            let formula = Formula::new(format!("=SUM({column}7:{column}{r})")).set_result(total);
            ws.write_with_format(r, c, formula, &total_cell)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_then_import_round_trips() {
        let b = Guarantee {
            contract_no: "2309/2026/250810/REICH-PHGVN".into(),
            customer: "REICH".into(),
            project: "Masterise".into(),
            categories: [(category::GUARANTEE_TYPE.to_string(), vec![category::SelectedValue { id: 1, name: "BL tạm ứng".into() }])].into(),
            bank: "Techcombank".into(),
            guarantee_no: "MD2627831144".into(),
            issue_date: Some("2026-10-05".into()),
            amount: 1158828509,
            deposit_rate: 7.5,
            expiry_date: "2027-01-20".into(),
            needs_renewal: true,
            next_reminder_at: Some("2027-01-11T14:35".into()),
            reminders: ["2027-01-08T09:00", "2027-01-11T14:35", "2027-02-03T00:00"]
                .map(|t| Reminder { remind_at: t.into(), ..Default::default() })
                .into(),
            note: "Gọi ngân hàng\nhỏi chị Lan".into(),
            emails: vec!["a@b.vn".into(), "c@d.vn".into()],
            ..Default::default()
        };
        let mut b2 = b.clone();
        b2.guarantee_no = String::new();
        b2.issue_date = None;
        b2.needs_renewal = false;
        b2.note = String::new();
        b2.emails = vec![];
        b2.reminders = vec![Reminder { remind_at: "2027-01-11T00:00".into(), ..Default::default() }];
        b2.next_reminder_at = Some("2027-01-11T00:00".into());
        let mut b3 = b.clone();
        b3.guarantee_no = "KHONG-NHAC".into();
        b3.amount = 0;
        b3.reminders = vec![];
        b3.next_reminder_at = None;
        let f = std::env::temp_dir().join(format!("tbl_test_{}.xlsx", std::process::id()));
        let p = f.to_str().unwrap();
        export(p, &[b.clone(), b2.clone(), b3.clone()], "dmy").unwrap();
        // The total row is right below the last guarantee, under the amount and deposit columns.
        let range = open_workbook_auto(p).unwrap().worksheet_range("Sổ theo dõi").unwrap();
        let amount_at = |r, c| read_amount(range.get_value((r, c)).unwrap()).unwrap();
        assert_eq!(cell_text(range.get_value((9, 0)).unwrap()), "Tổng");
        assert_eq!((amount_at(9, 8), amount_at(9, 10)), (amount_at(6, 8) + amount_at(7, 8), amount_at(6, 10) + amount_at(7, 10)));
        assert_eq!(cell_text(range.get_value((6, 15)).unwrap()), "08/01/2027 09:00; 03/02/2027 00:00");
        assert_eq!(cell_text(range.get_value((6, 16)).unwrap()), "a@b.vn; c@d.vn");
        assert_eq!((amount_at(9, 8), amount_at(9, 10)), (2317657018, 173824276));
        let c = rusqlite::Connection::open_in_memory().unwrap();
        crate::db::init_schema(&c).unwrap();
        let catalog = category::all_categories(&c, false).unwrap();
        let k = read(p, &[], "dmy", &catalog).unwrap();
        let mut expected = vec![b.clone(), b2.clone(), b3.clone()];
        for m in &mut expected {
            m.next_reminder_at = None;
        }
        assert!(k.errors.is_empty(), "{:?}", k.errors);
        assert_eq!(format!("{:?}", k.new_guarantees), format!("{expected:?}"));
        // Reads correctly even if the importing machine uses another date format.
        for (export_format, import_format) in [("dmy", "mdy"), ("mdy", "dmy"), ("ymd", "dmy")] {
            export(p, &[b.clone(), b3.clone()], export_format).unwrap();
            let k = read(p, &[], import_format, &catalog).unwrap();
            assert_eq!(format!("{:?}", k.new_guarantees), format!("{:?}", [&expected[0], &expected[2]]), "{export_format} {:?}", k.errors);
        }
        assert_eq!(read(p, &[b.clone()], "dmy", &[]).unwrap().duplicates.len(), 1);
        if let Ok(f) = std::env::var("SAMPLE_EXCEL") {
            export(&f, &[b, b2, b3], "dmy").unwrap();
        }
        std::fs::remove_file(f).unwrap();
    }

    #[test]
    fn imports_without_note_column() {
        let mut wb = Workbook::new();
        let w = wb.add_worksheet();
        for (c, t) in ["Số HĐ", "Ngày hết hạn"].iter().enumerate() {
            w.write(0, c as u16, *t).unwrap();
        }
        w.write(1, 0, "HD1").unwrap();
        w.write(1, 1, "20/01/2027").unwrap();
        let f = std::env::temp_dir().join(format!("tbl_no_note_{}.xlsx", std::process::id()));
        wb.save(&f).unwrap();
        let k = read(f.to_str().unwrap(), &[], "dmy", &[]).unwrap();
        std::fs::remove_file(f).unwrap();
        assert!(k.errors.is_empty(), "{:?}", k.errors);
        assert_eq!((k.new_guarantees.len(), k.new_guarantees[0].note.as_str()), (1, ""));
    }

    #[test]
    fn too_long_note_only_skips_that_row() {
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
        let f = std::env::temp_dir().join(format!("tbl_note_{}.xlsx", std::process::id()));
        wb.save(&f).unwrap();
        let k = read(f.to_str().unwrap(), &[], "dmy", &[]).unwrap();
        std::fs::remove_file(f).unwrap();
        assert_eq!((k.new_guarantees.len(), k.new_guarantees[0].contract_no.as_str()), (1, "HD1"));
        assert!(k.errors.len() == 1 && k.errors[0].starts_with("Dòng 3:"), "{:?}", k.errors);
    }

    #[test]
    fn reads_reminder_cells() {
        let s = |x: &str| Data::String(x.into());
        let one = |x: &str, dmy| read_remind_at(&s(x), dmy).unwrap().unwrap();
        assert_eq!(one("10/01/2027", true), "2027-01-10T09:00");
        assert_eq!(one("10/01/2027 8:05", true), "2027-01-10T08:05");
        assert_eq!(one("1/10/2027 08:05:00", false), "2027-01-10T08:05");
        assert_eq!(one("2027-01-10T00:00", true), "2027-01-10T00:00");
        assert_eq!(read_remind_at(&s(" "), true).unwrap(), None);
        assert_eq!(
            read_remind_ats(&s("10/01/2027; 11/01/2027 14:30;\n12/01/2027 ;"), true).unwrap(),
            ["2027-01-10T09:00", "2027-01-11T14:30", "2027-01-12T09:00"]
        );
        assert!(read_remind_ats(&s("10/01/2027; abc"), true).unwrap_err().contains("abc"));
        assert!(read_remind_at(&s("10/01/2027 25:00"), true).is_err());
        // Column "Ngày nhắc gia hạn" only accepts one value.
        assert!(read_remind_at(&s("10/01/2027; 11/01/2027"), true).is_err());
        // Real Excel date cell: 46397 is 10/01/2027.
        assert_eq!(read_remind_at(&Data::Float(46397.0), true).unwrap().unwrap(), "2027-01-10T09:00");
        assert_eq!(read_remind_at(&Data::Float(46397.0 + 8.0 / 24.0), true).unwrap().unwrap(), "2027-01-10T08:00");
        assert!(guess_dmy([s("10/5/2026 09:00; 20/1/2027 10:00")].iter(), false));
    }

    #[test]
    fn reads_text_cells() {
        let s = |x: &str| Data::String(x.into());
        assert_eq!(read_date(&s("10/5/2026"), false).unwrap().unwrap(), "2026-10-05");
        assert_eq!(read_date(&s("10/5/2026"), true).unwrap().unwrap(), "2026-05-10");
        assert_eq!(read_date(&s("20/1/2027"), false).unwrap().unwrap(), "2027-01-20");
        assert_eq!(read_date(&s("2027-01-20"), true).unwrap().unwrap(), "2027-01-20");
        assert!(!guess_dmy([s("10/5/2026"), s("1/20/2027")].iter(), true));
        assert!(guess_dmy([s("10/5/2026"), s("20/1/2027")].iter(), false));
        assert!(guess_dmy([s("10/5/2026")].iter(), true));
        assert!(read_date(&s("abc"), false).is_err());
        assert_eq!(read_amount(&s("1,158,828,509")).unwrap(), 1158828509);
        assert_eq!(read_rate(&s("10%")).unwrap(), 10.0);
        assert_eq!(read_rate(&Data::Float(0.1)).unwrap(), 10.0);
    }
}
