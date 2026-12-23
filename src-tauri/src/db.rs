//! Lưu trữ SQLite: bản ghi bảo lãnh, lịch nhắc và cài đặt.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type KetQua<T> = Result<T, String>;

pub fn loi(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub const DINH_DANG_GIO: &str = "%Y-%m-%dT%H:%M";

/// Thời điểm hiện tại theo giờ máy. Chuỗi dạng này so sánh được theo thứ tự từ điển.
pub fn bay_gio() -> String {
    Local::now().format(DINH_DANG_GIO).to_string()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BaoLanh {
    pub id: i64,
    pub so_hd: String,
    pub khach_hang: String,
    pub du_an: String,
    pub loai_bao_lanh: String,
    pub ngan_hang: String,
    pub so_thu: String,
    pub ngay_phat_hanh: Option<String>,
    pub gia_tri: i64,
    /// Đơn vị phần trăm, ví dụ 10.0 là 10%.
    pub ty_le_ky_quy: f64,
    pub ngay_het_han: String,
    pub can_gia_han: bool,
    /// Cột "Ngày nhắc gia hạn": tính từ lịch nhắc khi đọc, không dùng khi lưu.
    pub ngay_nhac_gia_han: Option<String>,
    pub ghi_chu: String,
    pub emails: Vec<String>,
    pub nhac: Vec<Nhac>,
    /// Chỉ có ở bản ghi trong tab Đã xóa.
    pub xoa_luc: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Nhac {
    pub id: i64,
    pub thoi_diem: String,
    pub mail_tt: String,
    pub mail_loi: Option<String>,
    pub dialog_tt: String,
}

/// Một lần nhắc kèm bản ghi của nó.
#[derive(Debug, Clone, Serialize)]
pub struct NhacDenHan {
    pub id: i64,
    pub so_lan_thu: i64,
    pub con_ngay: i64,
    pub bao_lanh: BaoLanh,
}

pub fn mo(duong_dan: &std::path::Path) -> KetQua<Connection> {
    let c = Connection::open(duong_dan).map_err(loi)?;
    khoi_tao(&c)?;
    Ok(c)
}

pub fn khoi_tao(c: &Connection) -> KetQua<()> {
    c.create_scalar_function(
        "bo_dau",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |x| Ok(crate::excel::rut_gon(&x.get::<String>(0)?)),
    )
    .map_err(loi)?;
    // mail_tt:   cho | da_gui | loi | that_bai | gop | bo_qua
    // dialog_tt: cho | dang_hien | nhac_lai | da_xem | gop | bo_qua
    c.execute_batch(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS bao_lanh (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL, ngay_nhac_gia_han TEXT,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS nhac (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            bao_lanh_id INTEGER NOT NULL REFERENCES bao_lanh(id) ON DELETE CASCADE,
            thoi_diem TEXT NOT NULL,
            nguon TEXT NOT NULL,
            mail_tt TEXT NOT NULL DEFAULT 'cho',
            mail_lan_thu INTEGER NOT NULL DEFAULT 0,
            mail_lai_luc TEXT, mail_loi TEXT,
            dialog_tt TEXT NOT NULL DEFAULT 'cho',
            dialog_lai_luc TEXT,
            UNIQUE (bao_lanh_id, thoi_diem));
         CREATE INDEX IF NOT EXISTS bao_lanh_het_han ON bao_lanh(ngay_het_han);
         DROP INDEX IF EXISTS nhac_thoi_diem;
         CREATE INDEX IF NOT EXISTS nhac_mail ON nhac(mail_tt, thoi_diem);
         CREATE INDEX IF NOT EXISTS nhac_dialog ON nhac(dialog_tt, thoi_diem);
         -- Bản ghi đã xóa, tách khỏi bảng chính. nhac là JSON để khôi phục nguyên lịch.
         CREATE TABLE IF NOT EXISTS luu_tru (
            id INTEGER PRIMARY KEY,
            so_hd TEXT NOT NULL, khach_hang TEXT NOT NULL, du_an TEXT NOT NULL,
            loai_bao_lanh TEXT NOT NULL, ngan_hang TEXT NOT NULL, so_thu TEXT NOT NULL,
            ngay_phat_hanh TEXT, gia_tri INTEGER NOT NULL, ty_le_ky_quy REAL NOT NULL,
            ngay_het_han TEXT NOT NULL, can_gia_han INTEGER NOT NULL,
            ghi_chu TEXT NOT NULL, emails TEXT NOT NULL,
            xoa_luc TEXT NOT NULL, nhac TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS luu_tru_xoa_luc ON luu_tru(xoa_luc);
         CREATE TABLE IF NOT EXISTS cai_dat (khoa TEXT PRIMARY KEY, gia_tri TEXT NOT NULL);",
    )
    .map_err(loi)
}

// ---------- Bản ghi ----------

const COT: &str = "b.id, b.so_hd, b.khach_hang, b.du_an, b.loai_bao_lanh, b.ngan_hang, b.so_thu,
    b.ngay_phat_hanh, b.gia_tri, b.ty_le_ky_quy, b.ngay_het_han, b.can_gia_han,
    b.ghi_chu, b.emails";
const SO_COT: usize = 14;

fn doc_dong(r: &Row) -> rusqlite::Result<BaoLanh> {
    let emails: String = r.get(13)?;
    Ok(BaoLanh {
        id: r.get(0)?,
        so_hd: r.get(1)?,
        khach_hang: r.get(2)?,
        du_an: r.get(3)?,
        loai_bao_lanh: r.get(4)?,
        ngan_hang: r.get(5)?,
        so_thu: r.get(6)?,
        ngay_phat_hanh: r.get(7)?,
        gia_tri: r.get(8)?,
        ty_le_ky_quy: r.get(9)?,
        ngay_het_han: r.get(10)?,
        can_gia_han: r.get(11)?,
        ngay_nhac_gia_han: None,
        ghi_chu: r.get(12)?,
        emails: serde_json::from_str(&emails).unwrap_or_default(),
        nhac: vec![],
        xoa_luc: None,
    })
}

/// Gắn lịch nhắc và ngày nhắc sắp tới vào từng bản ghi.
fn kem_nhac(c: &Connection, mut ds: Vec<BaoLanh>) -> KetQua<Vec<BaoLanh>> {
    let nay = bay_gio();
    let mut st = c
        .prepare(
            "SELECT id, thoi_diem, mail_tt, mail_loi, dialog_tt
             FROM nhac WHERE bao_lanh_id=?1 ORDER BY thoi_diem",
        )
        .map_err(loi)?;
    for b in &mut ds {
        b.nhac = st
            .query_map([b.id], |r| {
                Ok(Nhac {
                    id: r.get(0)?,
                    thoi_diem: r.get(1)?,
                    mail_tt: r.get(2)?,
                    mail_loi: r.get(3)?,
                    dialog_tt: r.get(4)?,
                })
            })
            .map_err(loi)?
            .collect::<Result<_, _>>()
            .map_err(loi)?;
        b.ngay_nhac_gia_han = ngay_nhac(&b.nhac, &nay);
    }
    Ok(ds)
}

/// Gần hết hạn nhất lên đầu.
const THU_TU: &str = "ORDER BY b.ngay_het_han, b.id DESC";

/// Toàn bộ sổ, dùng cho nhập và xuất Excel. Giao diện dùng `trang_danh_sach`.
pub fn danh_sach(c: &Connection) -> KetQua<Vec<BaoLanh>> {
    let ds = c
        .prepare(&format!("SELECT {COT} FROM bao_lanh b {THU_TU}"))
        .map_err(loi)?
        .query_map([], doc_dong)
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    kem_nhac(c, ds)
}

pub fn theo_ids(c: &Connection, ids: &[i64], da_xoa: bool) -> KetQua<Vec<BaoLanh>> {
    let bang = if da_xoa { "luu_tru" } else { "bao_lanh" };
    let mut st = c
        .prepare(&format!("SELECT {COT} FROM {bang} b WHERE b.id=?1"))
        .map_err(loi)?;
    let mut ds = vec![];
    for id in ids {
        ds.extend(st.query_row([id], doc_dong).optional().map_err(loi)?);
    }
    kem_nhac(c, ds)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Loc {
    pub chu: String,
    pub tu: String,
    pub den: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct TruyVan {
    /// "con" (còn hạn), "het" (hết hạn) hoặc "xoa" (đã xóa).
    pub tab: String,
    /// Cột sắp xếp; rỗng là mặc định của tab.
    pub sap: String,
    pub giam: bool,
    pub loc: BTreeMap<String, Loc>,
    pub trang: i64,
    pub so_dong: i64,
}

#[derive(Debug, Serialize)]
pub struct TrangDanhSach {
    pub dong: Vec<BaoLanh>,
    /// Trang thực tế, có thể nhỏ hơn trang yêu cầu khi dữ liệu ít đi.
    pub trang: i64,
    pub tong: i64,
    pub con: i64,
    pub het: i64,
    pub xoa: i64,
}

impl TruyVan {
    fn bang(&self) -> &'static str {
        if self.tab == "xoa" { "luu_tru" } else { "bao_lanh" }
    }

    /// Ngày nhắc sắp tới, hết thì lấy lần cuối; cùng quy tắc với `ngay_nhac`.
    fn bt_ngay_nhac(&self, bay_gio: &str) -> String {
        let nguon = if self.tab == "xoa" {
            "(SELECT json_extract(value,'$.thoi_diem') AS thoi_diem FROM json_each(b.nhac)) WHERE 1"
        } else {
            "nhac WHERE bao_lanh_id=b.id"
        };
        format!(
            "substr(COALESCE((SELECT MIN(thoi_diem) FROM {nguon} AND thoi_diem>'{bay_gio}'),
             (SELECT MAX(thoi_diem) FROM {nguon})),1,10)"
        )
    }

    fn thu_tu(&self, bay_gio: &str) -> KetQua<String> {
        let chu = |cot: &str| format!("NULLIF(bo_dau(b.{cot}),'')");
        let bt = match self.sap.as_str() {
            "" if self.tab == "xoa" => return Ok("ORDER BY b.xoa_luc DESC, b.id DESC".into()),
            // Tab hết hạn: vừa hết hạn lên đầu.
            "" if self.tab == "het" => return Ok("ORDER BY b.ngay_het_han DESC, b.id DESC".into()),
            "" => return Ok(THU_TU.into()),
            "so_hd" | "khach_hang" | "du_an" | "ngan_hang" | "so_thu" | "ghi_chu" => chu(&self.sap),
            "loai" => chu("loai_bao_lanh"),
            "phat_hanh" => "b.ngay_phat_hanh".into(),
            "gia_tri" => "b.gia_tri".into(),
            "ty_le" => "b.ty_le_ky_quy".into(),
            "ky_quy" => KY_QUY.into(),
            "het_han" => "b.ngay_het_han".into(),
            "gia_han" => "b.can_gia_han".into(),
            "nhac" => self.bt_ngay_nhac(bay_gio),
            "xoa_luc" if self.tab == "xoa" => "b.xoa_luc".into(),
            k => return Err(format!("Cột sắp xếp không hợp lệ: {k}")),
        };
        let chieu = if self.giam { "DESC" } else { "ASC" };
        // Ô trống luôn nằm cuối.
        Ok(format!("ORDER BY {bt} {chieu} NULLS LAST, b.id DESC"))
    }
}

const KY_QUY: &str = "round(b.gia_tri*b.ty_le_ky_quy/100)";

/// Mệnh đề WHERE và tham số cho tab cùng bộ lọc từng cột.
fn dieu_kien(q: &TruyVan, bay_gio: &str) -> KetQua<(String, Vec<Value>)> {
    let nay: Value = bay_gio[..10].to_string().into();
    let (dk, mut ts) = match q.tab.as_str() {
        "con" => ("b.ngay_het_han>=?", vec![nay]),
        "het" => ("b.ngay_het_han<?", vec![nay]),
        "xoa" => ("1", vec![]),
        k => return Err(format!("Tab không hợp lệ: {k}")),
    };
    let mut dk = dk.to_string();
    for (k, l) in &q.loc {
        let chu = |cot: &str, dk: &mut String, ts: &mut Vec<Value>| {
            let v = crate::excel::rut_gon(&l.chu);
            if !v.is_empty() {
                dk.push_str(&format!(" AND instr(bo_dau({cot}), ?)>0"));
                ts.push(v.into());
            }
        };
        let khoang = |bt: &str, la_so: bool, dk: &mut String, ts: &mut Vec<Value>| -> KetQua<()> {
            for (v, dau) in [(&l.tu, ">="), (&l.den, "<=")] {
                if v.is_empty() {
                    continue;
                }
                dk.push_str(&format!(" AND {bt}{dau}?"));
                ts.push(if la_so {
                    v.parse::<f64>().map_err(|_| format!("Số lọc không hợp lệ: {v}"))?.into()
                } else {
                    v.clone().into()
                });
            }
            Ok(())
        };
        match k.as_str() {
            "so_hd" => chu("b.so_hd", &mut dk, &mut ts),
            "khach_hang" => chu("b.khach_hang", &mut dk, &mut ts),
            "du_an" => chu("b.du_an", &mut dk, &mut ts),
            "loai" => chu("b.loai_bao_lanh", &mut dk, &mut ts),
            "ngan_hang" => chu("b.ngan_hang", &mut dk, &mut ts),
            "so_thu" => chu("b.so_thu", &mut dk, &mut ts),
            "ghi_chu" => chu("b.ghi_chu", &mut dk, &mut ts),
            "gia_han" => match l.chu.as_str() {
                "co" => dk.push_str(" AND b.can_gia_han=1"),
                "khong" => dk.push_str(" AND b.can_gia_han=0"),
                _ => {}
            },
            "phat_hanh" => khoang("b.ngay_phat_hanh", false, &mut dk, &mut ts)?,
            "het_han" => khoang("b.ngay_het_han", false, &mut dk, &mut ts)?,
            "gia_tri" => khoang("b.gia_tri", true, &mut dk, &mut ts)?,
            "ty_le" => khoang("b.ty_le_ky_quy", true, &mut dk, &mut ts)?,
            "ky_quy" => khoang(KY_QUY, true, &mut dk, &mut ts)?,
            "nhac" => khoang(&q.bt_ngay_nhac(bay_gio), false, &mut dk, &mut ts)?,
            "xoa_luc" if q.tab == "xoa" => khoang("substr(b.xoa_luc,1,10)", false, &mut dk, &mut ts)?,
            _ => return Err(format!("Cột lọc không hợp lệ: {k}")),
        }
    }
    Ok((dk, ts))
}

pub fn trang_danh_sach(c: &Connection, q: &TruyVan, bay_gio: &str) -> KetQua<TrangDanhSach> {
    let nay = &bay_gio[..10];
    let dem = |bang: &str, dk: &str, ts: Vec<Value>| -> KetQua<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {bang} b WHERE {dk}"), params_from_iter(ts), |r| r.get(0))
            .map_err(loi)
    };
    let con = dem("bao_lanh", "b.ngay_het_han>=?", vec![nay.to_string().into()])?;
    let het = dem("bao_lanh", "b.ngay_het_han<?", vec![nay.to_string().into()])?;
    let xoa = dem("luu_tru", "1", vec![])?;
    let (dk, mut ts) = dieu_kien(q, bay_gio)?;
    let tong = dem(q.bang(), &dk, ts.clone())?;
    let so_dong = q.so_dong.clamp(1, 1000);
    let trang = q.trang.clamp(1, ((tong + so_dong - 1) / so_dong).max(1));
    ts.push(so_dong.into());
    ts.push(((trang - 1) * so_dong).into());
    let da_xoa = q.tab == "xoa";
    let them = if da_xoa { ", b.xoa_luc, b.nhac" } else { "" };
    let dong = c
        .prepare(&format!(
            "SELECT {COT}{them} FROM {} b WHERE {dk} {} LIMIT ? OFFSET ?",
            q.bang(),
            q.thu_tu(bay_gio)?
        ))
        .map_err(loi)?
        .query_map(params_from_iter(ts), |r| {
            let mut b = doc_dong(r)?;
            if da_xoa {
                b.xoa_luc = r.get(SO_COT)?;
                b.nhac = serde_json::from_str(&r.get::<_, String>(SO_COT + 1)?).unwrap_or_default();
                b.ngay_nhac_gia_han = ngay_nhac(&b.nhac, bay_gio);
            }
            Ok(b)
        })
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    let dong = if da_xoa { dong } else { kem_nhac(c, dong)? };
    Ok(TrangDanhSach { dong, trang, tong, con, het, xoa })
}

/// Id của mọi bản ghi khớp tab và bộ lọc, cho nút "Chọn tất cả".
pub fn loc_ids(c: &Connection, q: &TruyVan, bay_gio: &str) -> KetQua<Vec<i64>> {
    let (dk, ts) = dieu_kien(q, bay_gio)?;
    c.prepare(&format!("SELECT b.id FROM {} b WHERE {dk}", q.bang()))
        .map_err(loi)?
        .query_map(params_from_iter(ts), |r| r.get(0))
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)
}

/// Các giá trị đã dùng nhiều nhất của mỗi cột, để gợi ý khi nhập.
pub fn goi_y(c: &Connection) -> KetQua<BTreeMap<&'static str, Vec<String>>> {
    ["khach_hang", "du_an", "loai_bao_lanh", "ngan_hang"]
        .into_iter()
        .map(|k| {
            let ds = c
                .prepare(&format!(
                    "SELECT {k} FROM bao_lanh WHERE {k}<>'' GROUP BY {k} ORDER BY COUNT(*) DESC LIMIT 200"
                ))
                .map_err(loi)?
                .query_map([], |r| r.get(0))
                .map_err(loi)?
                .collect::<Result<_, _>>()
                .map_err(loi)?;
            Ok((k, ds))
        })
        .collect()
}

/// Ngày của lần nhắc sắp tới; nếu đã qua hết thì lấy lần cuối. `ds` xếp tăng dần.
fn ngay_nhac(ds: &[Nhac], bay_gio: &str) -> Option<String> {
    ds.iter()
        .find(|n| n.thoi_diem.as_str() > bay_gio)
        .or(ds.last())
        .map(|n| n.thoi_diem[..10].to_string())
}

pub fn doc_ngay(s: &str) -> KetQua<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| format!("Ngày không hợp lệ: {s}"))
}

/// 3 lần nhắc mặc định lúc 9h: trước 3 ngày, trước 1 ngày và đúng ngày hết hạn.
pub fn lich_mac_dinh(ngay_het_han: &str) -> KetQua<Vec<Nhac>> {
    let d = doc_ngay(ngay_het_han)?;
    Ok([3, 1, 0]
        .iter()
        .map(|n| Nhac {
            thoi_diem: format!("{}T09:00", d - Duration::days(*n)),
            ..Default::default()
        })
        .collect())
}

/// Khớp với GHI_CHU_TOI_DA trong FormBaoLanh.tsx.
const GHI_CHU_TOI_DA: usize = 1000;

pub fn kiem_tra_ghi_chu(s: &str) -> KetQua<()> {
    match s.trim().chars().count() {
        n if n > GHI_CHU_TOI_DA => Err(format!("Ghi chú dài {n} ký tự, tối đa {GHI_CHU_TOI_DA}")),
        _ => Ok(()),
    }
}

fn kiem_tra(b: &BaoLanh) -> KetQua<()> {
    kiem_tra_ghi_chu(&b.ghi_chu)?;
    doc_ngay(&b.ngay_het_han).map_err(|_| "Chưa nhập ngày hết hạn hợp lệ".to_string())?;
    if let Some(d) = &b.ngay_phat_hanh {
        doc_ngay(d)?;
    }
    if b.gia_tri < 0 {
        return Err("Giá trị không được âm".into());
    }
    if !(0.0..=100.0).contains(&b.ty_le_ky_quy) {
        return Err("Tỷ lệ ký quỹ phải từ 0 đến 100%".into());
    }
    for e in &b.emails {
        crate::mail::kiem_tra_email(e)?;
    }
    Ok(())
}

/// Thêm mới (id = 0) hoặc cập nhật, kèm đồng bộ lịch nhắc.
pub fn luu(c: &mut Connection, b: &BaoLanh, bay_gio: &str) -> KetQua<i64> {
    let tx = c.transaction().map_err(loi)?;
    let id = luu_trong(&tx, b, bay_gio)?;
    tx.commit().map_err(loi)?;
    Ok(id)
}

pub fn luu_nhieu(c: &mut Connection, ds: &[BaoLanh], bay_gio: &str) -> KetQua<usize> {
    let tx = c.transaction().map_err(loi)?;
    for b in ds {
        luu_trong(&tx, b, bay_gio)?;
    }
    tx.commit().map_err(loi)?;
    Ok(ds.len())
}

fn luu_trong(c: &Connection, b: &BaoLanh, bay_gio: &str) -> KetQua<i64> {
    kiem_tra(b)?;
    let emails = serde_json::to_string(&b.emails).map_err(loi)?;
    let p = params![
        b.so_hd.trim(),
        b.khach_hang.trim(),
        b.du_an.trim(),
        b.loai_bao_lanh.trim(),
        b.ngan_hang.trim(),
        b.so_thu.trim(),
        b.ngay_phat_hanh,
        b.gia_tri,
        b.ty_le_ky_quy,
        b.ngay_het_han,
        b.can_gia_han,
        b.ghi_chu.trim(),
        emails,
        b.id
    ];
    let id = if b.id == 0 {
        c.execute(
            "INSERT INTO bao_lanh (so_hd, khach_hang, du_an, loai_bao_lanh, ngan_hang, so_thu,
                ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han,
                ghi_chu, emails)
             SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13 WHERE ?14 = 0",
            p,
        )
        .map_err(loi)?;
        c.last_insert_rowid()
    } else {
        let n = c
            .execute(
                "UPDATE bao_lanh SET so_hd=?1, khach_hang=?2, du_an=?3, loai_bao_lanh=?4,
                    ngan_hang=?5, so_thu=?6, ngay_phat_hanh=?7, gia_tri=?8, ty_le_ky_quy=?9,
                    ngay_het_han=?10, can_gia_han=?11, ghi_chu=?12,
                    emails=?13 WHERE id=?14",
                p,
            )
            .map_err(loi)?;
        if n == 0 {
            return Err("Bản ghi không còn tồn tại".into());
        }
        b.id
    };

    // Lịch mong muốn, mỗi thời điểm chỉ một lần nhắc.
    let mut muon: BTreeSet<String> = BTreeSet::new();
    for n in &b.nhac {
        NaiveDateTime::parse_from_str(&n.thoi_diem, DINH_DANG_GIO)
            .map_err(|_| format!("Thời gian nhắc không hợp lệ: {}", n.thoi_diem))?;
        muon.insert(n.thoi_diem.clone());
    }

    let cu: Vec<String> = c
        .prepare("SELECT thoi_diem FROM nhac WHERE bao_lanh_id=?1")
        .map_err(loi)?
        .query_map([id], |r| r.get(0))
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)?;
    for t in cu.iter().filter(|t| !muon.contains(*t)) {
        c.execute(
            "DELETE FROM nhac WHERE bao_lanh_id=?1 AND thoi_diem=?2",
            params![id, t],
        )
        .map_err(loi)?;
    }
    for t in &muon {
        // Mốc đã qua ngay từ lúc tạo thì bỏ qua. Mốc cũ giữ nguyên trạng thái để không nhắc trùng.
        let tt = if t.as_str() <= bay_gio { "bo_qua" } else { "cho" };
        c.execute(
            "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
             VALUES (?1,?2,'lich',?3,?3)
             ON CONFLICT (bao_lanh_id, thoi_diem) DO NOTHING",
            params![id, t, tt],
        )
        .map_err(loi)?;
    }
    Ok(id)
}

const COT_CHUNG: &str = "id, so_hd, khach_hang, du_an, loai_bao_lanh, ngan_hang, so_thu,
    ngay_phat_hanh, gia_tri, ty_le_ky_quy, ngay_het_han, can_gia_han, ghi_chu, emails";

/// Bản ghi đã xóa được giữ chừng này ngày rồi mới xóa hẳn.
pub const NGAY_GIU: i64 = 30;

/// Chạy các câu lệnh cho từng id trong một giao dịch: xong tất cả hoặc không đổi gì.
/// Trả về số bản ghi mà câu lệnh cuối tác động.
fn tung_id(c: &mut Connection, ids: &[i64], lenh: &[String]) -> KetQua<usize> {
    let tx = c.transaction().map_err(loi)?;
    let mut n = 0;
    {
        let mut st = lenh.iter().map(|l| tx.prepare(l)).collect::<Result<Vec<_>, _>>().map_err(loi)?;
        for id in ids {
            let mut k = 0;
            for s in &mut st {
                k = s.execute([id]).map_err(loi)?;
            }
            n += k;
        }
    }
    tx.commit().map_err(loi)?;
    Ok(n)
}

/// Chuyển bản ghi cùng lịch nhắc sang bảng lưu trữ; từ đó không nhắc nữa.
pub fn xoa(c: &mut Connection, ids: &[i64], bay_gio: &str) -> KetQua<usize> {
    tung_id(
        c,
        ids,
        &[
            format!(
                "INSERT INTO luu_tru ({COT_CHUNG}, xoa_luc, nhac)
                 SELECT {COT_CHUNG}, '{bay_gio}', (SELECT json_group_array(json_object(
                    'thoi_diem', thoi_diem, 'mail_tt', mail_tt, 'mail_loi', mail_loi, 'dialog_tt', dialog_tt))
                    FROM (SELECT * FROM nhac WHERE bao_lanh_id=bao_lanh.id ORDER BY thoi_diem))
                 FROM bao_lanh WHERE id=?1"
            ),
            "DELETE FROM bao_lanh WHERE id=?1".into(),
        ],
    )
}

/// Đưa về bảng chính. Mốc nhắc trôi qua trong lúc đã xóa thì bỏ qua, không nhắc dồn.
pub fn khoi_phuc(c: &mut Connection, ids: &[i64], bay_gio: &str) -> KetQua<usize> {
    let tt = |cot: &str, xong: &str| {
        format!(
            "CASE WHEN json_extract(value,'$.{cot}') IN ({xong}) THEN json_extract(value,'$.{cot}')
             WHEN json_extract(value,'$.thoi_diem')<='{bay_gio}' THEN 'bo_qua' ELSE 'cho' END"
        )
    };
    tung_id(
        c,
        ids,
        &[
            format!("INSERT INTO bao_lanh ({COT_CHUNG}) SELECT {COT_CHUNG} FROM luu_tru WHERE id=?1"),
            format!(
                "INSERT INTO nhac (bao_lanh_id, thoi_diem, nguon, mail_tt, dialog_tt)
                 SELECT l.id, json_extract(value,'$.thoi_diem'), 'lich', {}, {}
                 FROM luu_tru l, json_each(l.nhac) WHERE l.id=?1",
                tt("mail_tt", "'da_gui','that_bai','gop','bo_qua'"),
                tt("dialog_tt", "'da_xem','gop','bo_qua'")
            ),
            "DELETE FROM luu_tru WHERE id=?1".into(),
        ],
    )
}

pub fn xoa_vinh_vien(c: &mut Connection, ids: &[i64]) -> KetQua<usize> {
    tung_id(c, ids, &["DELETE FROM luu_tru WHERE id=?1".into()])
}

/// Xóa hẳn các bản ghi đã nằm trong lưu trữ đủ số ngày giữ.
pub fn don_luu_tru(c: &Connection, bay_gio: &str) -> KetQua<usize> {
    let moc = NaiveDateTime::parse_from_str(bay_gio, DINH_DANG_GIO).map_err(loi)? - Duration::days(NGAY_GIU);
    c.execute("DELETE FROM luu_tru WHERE xoa_luc<=?1", [moc.format(DINH_DANG_GIO).to_string()])
        .map_err(loi)
}

// ---------- Lịch nhắc ----------

/// Nếu một bản ghi có nhiều lần nhắc cùng đến hạn (ví dụ máy tắt mấy ngày) thì chỉ giữ
/// lần mới nhất. `kenh` là "mail" hoặc "dialog".
fn gop(c: &Connection, kenh: &str, dang_mo: &str, bay_gio: &str) -> KetQua<()> {
    c.execute(
        &format!(
            "UPDATE nhac SET {kenh}_tt='gop'
             WHERE {kenh}_tt IN ({dang_mo}) AND thoi_diem<=?1 AND EXISTS (
                SELECT 1 FROM nhac m WHERE m.bao_lanh_id=nhac.bao_lanh_id
                  AND m.thoi_diem<=?1 AND m.thoi_diem>nhac.thoi_diem AND m.{kenh}_tt<>'bo_qua')"
        ),
        [bay_gio],
    )
    .map(|_| ())
    .map_err(loi)
}

fn lay_nhac(c: &Connection, dieu_kien: &str, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    let hom_nay = doc_ngay(&bay_gio[..10])?;
    let mut st = c
        .prepare(&format!(
            "SELECT {COT}, n.id, n.mail_lan_thu FROM nhac n JOIN bao_lanh b ON b.id=n.bao_lanh_id
             WHERE {dieu_kien} AND n.thoi_diem<=?1 ORDER BY b.ngay_het_han, n.id"
        ))
        .map_err(loi)?;
    let ds = st
        .query_map([bay_gio], |r| {
            Ok((doc_dong(r)?, r.get(SO_COT)?, r.get(SO_COT + 1)?))
        })
        .map_err(loi)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(loi)?;
    ds.into_iter()
        .map(|(b, id, so_lan_thu)| {
            Ok(NhacDenHan {
                id,
                so_lan_thu,
                con_ngay: (doc_ngay(&b.ngay_het_han)? - hom_nay).num_days(),
                bao_lanh: b,
            })
        })
        .collect()
}

/// Các lần nhắc vừa đến giờ hiện dialog; đồng thời chuyển sang "dang_hien".
pub fn dialog_moi(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    gop(c, "dialog", "'cho','dang_hien','nhac_lai'", bay_gio)?;
    let ds = lay_nhac(
        c,
        "(n.dialog_tt='cho' OR (n.dialog_tt='nhac_lai' AND n.dialog_lai_luc<=?1))",
        bay_gio,
    )?;
    for n in &ds {
        c.execute("UPDATE nhac SET dialog_tt='dang_hien' WHERE id=?1", [n.id])
            .map_err(loi)?;
    }
    Ok(ds)
}

pub fn dialog_dang_hien(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    lay_nhac(c, "n.dialog_tt='dang_hien'", bay_gio)
}

pub fn da_xem(c: &Connection, ids: &[i64]) -> KetQua<()> {
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='da_xem' WHERE id=?1 AND dialog_tt='dang_hien'",
            [id],
        )
        .map_err(loi)?;
    }
    Ok(())
}

/// Mở chi tiết từ toast cũng tính là đã xem lần nhắc đang hiện của bản ghi đó.
pub fn da_xem_ban_ghi(c: &Connection, bao_lanh_id: i64) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET dialog_tt='da_xem' WHERE bao_lanh_id=?1 AND dialog_tt IN ('dang_hien','nhac_lai')",
        [bao_lanh_id],
    )
    .map(|_| ())
    .map_err(loi)
}

pub fn nhac_lai(c: &Connection, ids: &[i64], luc: &str) -> KetQua<()> {
    NaiveDateTime::parse_from_str(luc, DINH_DANG_GIO).map_err(loi)?;
    for id in ids {
        c.execute(
            "UPDATE nhac SET dialog_tt='nhac_lai', dialog_lai_luc=?2
             WHERE id=?1 AND dialog_tt='dang_hien'",
            params![id, luc],
        )
        .map_err(loi)?;
    }
    Ok(())
}

pub fn mail_den_han(c: &Connection, bay_gio: &str) -> KetQua<Vec<NhacDenHan>> {
    gop(c, "mail", "'cho','loi'", bay_gio)?;
    // Lỗi suốt 7 ngày thì ngừng thử.
    let han = (doc_ngay(&bay_gio[..10])? - Duration::days(7)).to_string();
    c.execute(
        "UPDATE nhac SET mail_tt='that_bai' WHERE mail_tt='loi' AND thoi_diem<?1",
        [han],
    )
    .map_err(loi)?;
    lay_nhac(
        c,
        "n.mail_tt IN ('cho','loi') AND (n.mail_lai_luc IS NULL OR n.mail_lai_luc<=?1)",
        bay_gio,
    )
}

pub fn mail_xong(c: &Connection, id: i64) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET mail_tt='da_gui', mail_loi=NULL, mail_lai_luc=NULL WHERE id=?1",
        [id],
    )
    .map(|_| ())
    .map_err(loi)
}

/// Ghi nhận lỗi gửi mail và hẹn thử lại, giãn dần 1, 5, 15, 30 rồi 60 phút.
pub fn mail_hong(c: &Connection, n: &NhacDenHan, ly_do: &str, bay_gio: &str) -> KetQua<()> {
    let phut = [1, 5, 15, 30]
        .get(n.so_lan_thu as usize)
        .copied()
        .unwrap_or(60);
    let lai = NaiveDateTime::parse_from_str(bay_gio, DINH_DANG_GIO).map_err(loi)?
        + Duration::minutes(phut);
    c.execute(
        "UPDATE nhac SET mail_tt='loi', mail_lan_thu=mail_lan_thu+1, mail_loi=?2, mail_lai_luc=?3
         WHERE id=?1",
        params![n.id, ly_do, lai.format(DINH_DANG_GIO).to_string()],
    )
    .map(|_| ())
    .map_err(loi)
}

/// Bỏ thời gian chờ để vòng quét kế tiếp gửi lại ngay.
pub fn mail_thu_lai_ngay(c: &Connection) -> KetQua<()> {
    c.execute(
        "UPDATE nhac SET mail_lan_thu=0, mail_lai_luc=NULL WHERE mail_tt='loi'",
        [],
    )
    .map(|_| ())
    .map_err(loi)
}

#[derive(Serialize)]
pub struct MailLoi {
    pub so_luong: i64,
    pub ly_do: Option<String>,
}

pub fn mail_loi(c: &Connection) -> KetQua<MailLoi> {
    c.query_row(
        "SELECT COUNT(*), MAX(mail_loi) FROM nhac WHERE mail_tt='loi'",
        [],
        |r| {
            Ok(MailLoi {
                so_luong: r.get(0)?,
                ly_do: r.get(1)?,
            })
        },
    )
    .map_err(loi)
}

// ---------- Cài đặt ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CauHinh {
    pub smtp_host: String,
    pub smtp_port: u16,
    pub email_gui: String,
    pub ten_gui: String,
    pub email_nhan: Vec<String>,
    /// "dmy", "mdy" hoặc "ymd".
    pub dinh_dang_ngay: String,
    pub tu_khoi_dong: bool,
    /// Task Scheduler mở lại ứng dụng nếu nó đang tắt. Cấu hình lưu từ bản cũ chưa có mục này.
    #[serde(default = "dung")]
    pub tu_mo_lai: bool,
    /// Chỉ để giao diện biết đã lưu mật khẩu hay chưa; mật khẩu không bao giờ trả ra ngoài.
    #[serde(default)]
    pub co_mat_khau: bool,
}

fn dung() -> bool {
    true
}

pub fn doc_khoa(c: &Connection, khoa: &str) -> KetQua<Option<String>> {
    c.query_row("SELECT gia_tri FROM cai_dat WHERE khoa=?1", [khoa], |r| {
        r.get(0)
    })
    .optional()
    .map_err(loi)
}

pub fn ghi_khoa(c: &Connection, khoa: &str, gia_tri: &str) -> KetQua<()> {
    c.execute(
        "INSERT INTO cai_dat VALUES (?1,?2)
         ON CONFLICT (khoa) DO UPDATE SET gia_tri=excluded.gia_tri",
        params![khoa, gia_tri],
    )
    .map(|_| ())
    .map_err(loi)
}

pub fn doc_cau_hinh(c: &Connection) -> KetQua<CauHinh> {
    if let Some(s) = doc_khoa(c, "cau_hinh")? {
        return serde_json::from_str(&s).map_err(loi);
    }
    Ok(CauHinh {
        smtp_host: "smtp.gmail.com".into(),
        smtp_port: 587,
        email_gui: String::new(),
        ten_gui: "Nhắc hạn thư bảo lãnh".into(),
        email_nhan: vec![],
        dinh_dang_ngay: "dmy".into(),
        tu_khoi_dong: true,
        tu_mo_lai: true,
        co_mat_khau: false,
    })
}

pub fn ghi_cau_hinh(c: &Connection, h: &CauHinh) -> KetQua<()> {
    ghi_khoa(c, "cau_hinh", &serde_json::to_string(h).map_err(loi)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kho() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        khoi_tao(&c).unwrap();
        c
    }

    fn mau() -> BaoLanh {
        BaoLanh {
            so_thu: "MD1".into(),
            ngay_het_han: "2027-01-20".into(),
            nhac: lich_mac_dinh("2027-01-20").unwrap(),
            ..Default::default()
        }
    }

    #[test]
    fn mac_dinh_ba_lan_luc_9h() {
        let t: Vec<_> = mau().nhac.into_iter().map(|n| n.thoi_diem).collect();
        assert_eq!(t, ["2027-01-17T09:00", "2027-01-19T09:00", "2027-01-20T09:00"]);
    }

    #[test]
    fn nhac_dung_gio_va_khong_trung() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T08:59").unwrap().is_empty());
        let ds = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        assert_eq!((ds.len(), ds[0].con_ngay), (1, 3));
        assert!(dialog_moi(&c, "2027-01-17T09:01").unwrap().is_empty());
        assert_eq!(dialog_dang_hien(&c, "2027-01-17T09:01").unwrap().len(), 1);
        da_xem(&c, &[ds[0].id]).unwrap();
        assert!(dialog_dang_hien(&c, "2027-01-17T09:01").unwrap().is_empty());
    }

    #[test]
    fn mail_loi_chi_gui_lai_mail() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-17T09:00";
        let d = dialog_moi(&c, t).unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        let m = mail_den_han(&c, t).unwrap();
        mail_hong(&c, &m[0], "mất mạng", t).unwrap();
        assert!(mail_den_han(&c, t).unwrap().is_empty());
        assert_eq!(mail_loi(&c).unwrap().so_luong, 1);
        let m = mail_den_han(&c, "2027-01-17T09:01").unwrap();
        assert_eq!(m.len(), 1);
        assert!(dialog_moi(&c, "2027-01-17T09:01").unwrap().is_empty());
        mail_xong(&c, m[0].id).unwrap();
        assert!(mail_den_han(&c, "2027-01-17T10:00").unwrap().is_empty());
    }

    #[test]
    fn may_tat_nhieu_ngay_chi_nhac_mot_lan() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let t = "2027-01-22T10:00";
        let d = dialog_moi(&c, t).unwrap();
        assert_eq!((d.len(), d[0].con_ngay), (1, -2));
        assert_eq!(mail_den_han(&c, t).unwrap().len(), 1);
    }

    #[test]
    fn ngay_nhac_lay_lan_sap_toi() {
        let ds = mau().nhac;
        assert_eq!(ngay_nhac(&ds, "2027-01-17T09:00").unwrap(), "2027-01-19");
        assert_eq!(ngay_nhac(&ds, "2027-02-01T09:00").unwrap(), "2027-01-20");
        assert!(ngay_nhac(&[], "2027-02-01T09:00").is_none());
    }

    #[test]
    fn cau_hinh_ban_cu_mac_dinh_tu_mo_lai() {
        let c = kho();
        let mut v = serde_json::to_value(doc_cau_hinh(&c).unwrap()).unwrap();
        v.as_object_mut().unwrap().remove("tu_mo_lai");
        ghi_khoa(&c, "cau_hinh", &v.to_string()).unwrap();
        assert!(doc_cau_hinh(&c).unwrap().tu_mo_lai);
    }

    #[test]
    fn loc_va_phan_trang() {
        let mut c = kho();
        for i in 0..25 {
            let b = BaoLanh {
                so_thu: format!("T{i}"),
                khach_hang: if i % 2 == 0 { "Hòa Bình" } else { "Đông Á" }.into(),
                gia_tri: i * 100,
                ty_le_ky_quy: 10.0,
                can_gia_han: i < 5,
                ..mau()
            };
            luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        }
        let q = |tab: &str, trang, loc: &[(&str, &str, &str, &str)]| TruyVan {
            tab: tab.into(),
            sap: String::new(),
            giam: false,
            trang,
            so_dong: 10,
            loc: loc
                .iter()
                .map(|(k, chu, tu, den)| {
                    (k.to_string(), Loc { chu: chu.to_string(), tu: tu.to_string(), den: den.to_string() })
                })
                .collect(),
        };
        let xem = |q: TruyVan, t: &str| trang_danh_sach(&c, &q, t).unwrap();
        let t = "2027-01-18T10:00";
        let r = xem(q("con", 99, &[]), t);
        assert_eq!((r.tong, r.trang, r.dong.len(), r.con, r.het), (25, 3, 5, 25, 0));
        assert_eq!(r.dong[0].nhac.len(), 3);
        // Đúng ngày hết hạn vẫn còn hạn, hôm sau mới hết.
        assert_eq!(xem(q("con", 1, &[]), "2027-01-20T23:59").tong, 25);
        assert_eq!(xem(q("het", 1, &[]), "2027-01-21T00:00").tong, 25);
        assert_eq!(xem(q("con", 1, &[("khach_hang", "dong a", "", "")]), t).tong, 12);
        assert_eq!(xem(q("con", 1, &[("gia_tri", "", "500", "700"), ("khach_hang", "HOA", "", "")]), t).tong, 1);
        assert_eq!(xem(q("con", 1, &[("ky_quy", "", "", "20")]), t).tong, 3);
        assert_eq!(xem(q("con", 1, &[("gia_han", "co", "", "")]), t).tong, 5);
        assert_eq!(xem(q("con", 1, &[("nhac", "", "2027-01-19", "2027-01-19")]), t).tong, 25);
        assert_eq!(xem(q("con", 1, &[("nhac", "", "2027-01-20", "")]), t).tong, 0);
        assert_eq!(xem(q("con", 1, &[("so_thu", "%' OR 1=1", "", "")]), t).tong, 0);
        let sap = |sap: &str, giam| {
            let r = xem(TruyVan { sap: sap.into(), giam, ..q("con", 1, &[]) }, t);
            (r.dong[0].khach_hang.clone(), r.dong[0].gia_tri)
        };
        assert_eq!(sap("gia_tri", false).1, 0);
        assert_eq!(sap("gia_tri", true).1, 2400);
        assert_eq!(sap("khach_hang", false).0, "Đông Á");
        assert_eq!(sap("khach_hang", true).0, "Hòa Bình");
        let ten = ["so_hd", "du_an", "loai", "ngan_hang", "so_thu", "phat_hanh", "ty_le", "ky_quy", "het_han", "gia_han", "nhac", "ghi_chu"];
        for k in ten {
            for tab in ["con", "het", "xoa"] {
                trang_danh_sach(&c, &TruyVan { sap: k.into(), ..q(tab, 1, &[]) }, t).unwrap();
            }
        }
        assert!(trang_danh_sach(&c, &TruyVan { sap: "id; DROP".into(), ..q("con", 1, &[]) }, t).is_err());
        assert_eq!(loc_ids(&c, &q("con", 1, &[]), t).unwrap().len(), 25);
        assert_eq!(goi_y(&c).unwrap()["khach_hang"], ["Hòa Bình", "Đông Á"]);
    }

    #[test]
    fn ghi_chu_toi_da_1000_ky_tu() {
        let mut c = kho();
        let mut luu_dai = |n: usize| {
            let b = BaoLanh { ghi_chu: format!(" {}\n", "ữ".repeat(n)), ..mau() };
            luu(&mut c, &b, "2027-01-01T08:00")
        };
        assert!(luu_dai(1000).is_ok());
        assert!(luu_dai(1001).unwrap_err().contains("1001"));
    }

    #[test]
    fn mac_dinh_gan_han_nhat_len_dau() {
        let mut c = kho();
        for d in ["2027-03-01", "2027-01-05", "2027-01-20", "2026-12-01", "2027-01-10"] {
            let b = BaoLanh { ngay_het_han: d.into(), nhac: vec![], ..mau() };
            luu(&mut c, &b, "2026-11-01T08:00").unwrap();
        }
        let xem = |tab: &str| -> Vec<String> {
            let q = TruyVan { tab: tab.into(), so_dong: 10, ..Default::default() };
            let r = trang_danh_sach(&c, &q, "2027-01-10T08:00").unwrap();
            r.dong.into_iter().map(|b| b.ngay_het_han).collect()
        };
        assert_eq!(xem("con"), ["2027-01-10", "2027-01-20", "2027-03-01"]);
        assert_eq!(xem("het"), ["2027-01-05", "2026-12-01"]);
    }

    #[test]
    fn xoa_khoi_phuc_va_tu_don() {
        let mut c = kho();
        let mut b = mau();
        b.ghi_chu = "giữ nguyên".into();
        b.emails = vec!["a@b.vn".into()];
        let id = luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        let truoc = danh_sach(&c).unwrap();

        assert_eq!(xoa(&mut c, &[id], "2027-01-17T10:00").unwrap(), 1);
        assert!(danh_sach(&c).unwrap().is_empty());
        // Đã xóa thì không nhắc.
        assert!(dialog_moi(&c, "2027-01-19T09:00").unwrap().is_empty());
        assert!(mail_den_han(&c, "2027-01-19T09:00").unwrap().is_empty());
        let q = TruyVan { tab: "xoa".into(), trang: 1, so_dong: 10, ..Default::default() };
        let r = trang_danh_sach(&c, &q, "2027-01-19T09:00").unwrap();
        assert_eq!((r.tong, r.xoa, r.dong[0].nhac.len()), (1, 1, 3));
        assert_eq!(r.dong[0].xoa_luc.as_deref(), Some("2027-01-17T10:00"));
        assert_eq!(r.dong[0].ngay_nhac_gia_han.as_deref(), Some("2027-01-20"));

        assert_eq!(khoi_phuc(&mut c, &[id], "2027-01-19T10:00").unwrap(), 1);
        let sau = danh_sach(&c).unwrap();
        assert_eq!((sau[0].id, &sau[0].ghi_chu, &sau[0].emails), (truoc[0].id, &truoc[0].ghi_chu, &truoc[0].emails));
        let tt: Vec<_> = sau[0].nhac.iter().map(|n| n.dialog_tt.as_str()).collect();
        assert_eq!(tt, ["da_xem", "bo_qua", "cho"]);
        assert_eq!(dialog_moi(&c, "2027-01-20T09:00").unwrap().len(), 1);

        xoa(&mut c, &[id], "2027-02-01T10:00").unwrap();
        assert_eq!(don_luu_tru(&c, "2027-03-03T09:59").unwrap(), 0);
        assert_eq!(don_luu_tru(&c, "2027-03-03T10:00").unwrap(), 1);
        let id = luu(&mut c, &b, "2027-01-01T08:00").unwrap();
        xoa(&mut c, &[id], "2027-01-02T08:00").unwrap();
        assert_eq!(xoa_vinh_vien(&mut c, &[id]).unwrap(), 1);
        assert_eq!(khoi_phuc(&mut c, &[id], "2027-01-02T08:00").unwrap(), 0);
    }

    #[test]
    fn nhac_lai_sau() {
        let mut c = kho();
        luu(&mut c, &mau(), "2027-01-01T08:00").unwrap();
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        nhac_lai(&c, &[d[0].id], "2027-01-17T09:30").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T09:29").unwrap().is_empty());
        assert_eq!(dialog_moi(&c, "2027-01-17T09:30").unwrap().len(), 1);
    }

    #[test]
    fn sua_ban_ghi_giu_trang_thai_va_doi_lich() {
        let mut c = kho();
        let mut b = mau();
        b.nhac.push(Nhac { thoi_diem: "2027-01-11T09:00".into(), ..Default::default() });
        b.id = luu(&mut c, &b, "2027-01-12T08:00").unwrap();
        let ds = danh_sach(&c).unwrap();
        assert_eq!(ds[0].nhac.len(), 4);
        assert_eq!(ds[0].nhac[0].dialog_tt, "bo_qua"); // mốc đã qua lúc tạo
        let d = dialog_moi(&c, "2027-01-17T09:00").unwrap();
        da_xem(&c, &[d[0].id]).unwrap();
        // Lưu lại không đổi lịch: không nhắc lại lần đã xem.
        luu(&mut c, &b, "2027-01-17T09:05").unwrap();
        assert!(dialog_moi(&c, "2027-01-17T09:06").unwrap().is_empty());
        // Gia hạn: lịch cũ bị thay hết.
        b.ngay_het_han = "2027-06-20".into();
        b.nhac = lich_mac_dinh(&b.ngay_het_han).unwrap();
        luu(&mut c, &b, "2027-01-17T09:10").unwrap();
        assert!(dialog_moi(&c, "2027-01-20T09:00").unwrap().is_empty());
        assert_eq!(danh_sach(&c).unwrap()[0].nhac.len(), 3);
        assert_eq!(xoa(&mut c, &[b.id, 999], "2027-01-17T09:20").unwrap(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM nhac", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0);
    }
}
