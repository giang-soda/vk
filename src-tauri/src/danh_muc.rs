//! Danh mục: các trường của thư bảo lãnh chỉ được chọn từ danh sách giá trị do người dùng quản lý.
//!
//! Bảng `thu_gia_tri` nối id thư với id giá trị, dùng chung cho mọi danh mục, cả thư trong sổ lẫn
//! thư đã xóa (hai bảng dùng chung dãy id). Thêm danh mục mới: thêm một mục vào `TRUONG`, một ô
//! `ODanhMuc` trong form và một cột trong danh sách; không phải đổi cấu trúc cơ sở dữ liệu.

use crate::db::{loi, BaoLanh, KetQua};
use crate::excel::rut_gon;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

struct Truong {
    khoa: &'static str,
    ten: &'static str,
    mac_dinh: &'static [&'static str],
}

pub const LOAI_BAO_LANH: &str = "loai_bao_lanh";

const TRUONG: &[Truong] = &[Truong {
    khoa: LOAI_BAO_LANH,
    ten: "Loại bảo lãnh",
    mac_dinh: &["BL tạm ứng", "BL thực hiện hợp đồng", "BL bảo hành"],
}];

const TEN_TOI_DA: usize = 100;

/// Giá trị đã chọn của một thư. Id 0 là giá trị mới trong file Excel, chưa có trong danh mục.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DaChon {
    pub id: i64,
    pub ten: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct GiaTri {
    pub id: i64,
    pub ten: String,
    /// Số thư đang dùng trong sổ và trong trang Đã xóa; chỉ đếm khi được yêu cầu.
    pub dang_dung: i64,
    pub da_xoa: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DanhMuc {
    pub khoa: &'static str,
    pub ten: &'static str,
    pub nhieu: bool,
    pub gia_tri: Vec<GiaTri>,
}

fn truong(khoa: &str) -> KetQua<&'static Truong> {
    TRUONG.iter().find(|t| t.khoa == khoa).ok_or_else(|| format!("Danh mục không hợp lệ: {khoa}"))
}

fn gon(s: &str) -> String {
    s.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cung_ten(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Tách "A; B" thành từng giá trị, bỏ ô trống và giá trị lặp.
fn tach(s: &str) -> Vec<String> {
    let mut ds: Vec<String> = vec![];
    for v in s.split([';', '\n']).map(gon) {
        if !v.is_empty() && !ds.iter().any(|x| cung_ten(x, &v)) {
            ds.push(v);
        }
    }
    ds
}

fn kiem_tra_ten(ten: &str) -> KetQua<String> {
    let t = gon(ten);
    if t.is_empty() {
        return Err("Chưa nhập tên giá trị".into());
    }
    if t.contains(';') {
        return Err("Tên giá trị không được chứa dấu chấm phẩy".into());
    }
    if t.chars().count() > TEN_TOI_DA {
        return Err(format!("Tên giá trị dài quá {TEN_TOI_DA} ký tự"));
    }
    Ok(t)
}

/// Tạo bảng danh mục và chuyển cột chữ của bản cũ sang id. Chỉ chạy một lần, trong giao dịch
/// của `db::nang_cap`.
pub fn nang_cap_1(c: &Connection) -> KetQua<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS danh_muc (khoa TEXT PRIMARY KEY, nhieu INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS danh_muc_gia_tri (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            khoa TEXT NOT NULL REFERENCES danh_muc(khoa),
            ten TEXT NOT NULL,
            UNIQUE (khoa, ten));
         -- thu_id là id trong bao_lanh hoặc luu_tru nên không khai báo khóa ngoại được;
         -- hai trigger dưới dọn liên kết khi thư không còn ở cả hai bảng.
         CREATE TABLE thu_gia_tri (
            thu_id INTEGER NOT NULL,
            gia_tri_id INTEGER NOT NULL REFERENCES danh_muc_gia_tri(id),
            PRIMARY KEY (thu_id, gia_tri_id)) WITHOUT ROWID;
         CREATE INDEX thu_gia_tri_nguoc ON thu_gia_tri(gia_tri_id, thu_id);",
    )
    .map_err(loi)?;
    let khoa = LOAI_BAO_LANH;
    let t = truong(khoa)?;
    // Sổ đã có danh mục thì không thêm lại giá trị mặc định mà người dùng đã xóa.
    if c.execute("INSERT OR IGNORE INTO danh_muc (khoa) VALUES (?1)", [khoa]).map_err(loi)? > 0 {
        for v in t.mac_dinh {
            them_vao(c, khoa, &gon(v))?;
        }
    }
    let mut ds = doc(c, t)?.gia_tri;
    let mut nhieu = false;
    for bang in ["bao_lanh", "luu_tru"] {
        let chuoi: Vec<String> = c
            .prepare(&format!("SELECT DISTINCT loai_bao_lanh FROM {bang} WHERE loai_bao_lanh<>''"))
            .map_err(loi)?
            .query_map([], |r| r.get(0))
            .map_err(loi)?
            .collect::<Result<_, _>>()
            .map_err(loi)?;
        for cu in chuoi {
            let gia_tri = tach(&cu);
            nhieu |= gia_tri.len() > 1;
            for v in gia_tri {
                let id = match ds.iter().find(|g| cung_ten(&g.ten, &v)) {
                    Some(g) => g.id,
                    None => {
                        let id = them_vao(c, khoa, &v)?;
                        ds.push(GiaTri { id, ten: v, dang_dung: 0, da_xoa: 0 });
                        id
                    }
                };
                c.execute(
                    &format!("INSERT OR IGNORE INTO thu_gia_tri SELECT id, ?1 FROM {bang} WHERE loai_bao_lanh=?2"),
                    params![id, cu],
                )
                .map_err(loi)?;
            }
        }
        c.execute_batch(&format!("ALTER TABLE {bang} DROP COLUMN loai_bao_lanh;")).map_err(loi)?;
    }
    if nhieu {
        c.execute("UPDATE danh_muc SET nhieu=1 WHERE khoa=?1", [khoa]).map_err(loi)?;
    }
    c.execute_batch(
        "CREATE TRIGGER bao_lanh_don_gia_tri AFTER DELETE ON bao_lanh
         WHEN NOT EXISTS (SELECT 1 FROM luu_tru WHERE id=OLD.id)
         BEGIN DELETE FROM thu_gia_tri WHERE thu_id=OLD.id; END;
         CREATE TRIGGER luu_tru_don_gia_tri AFTER DELETE ON luu_tru
         WHEN NOT EXISTS (SELECT 1 FROM bao_lanh WHERE id=OLD.id)
         BEGIN DELETE FROM thu_gia_tri WHERE thu_id=OLD.id; END;",
    )
    .map_err(loi)
}

/// Danh mục khai báo thêm trong `TRUONG` ở bản mới thì được tạo kèm giá trị mặc định.
pub fn them_danh_muc_moi(c: &Connection) -> KetQua<()> {
    for t in TRUONG {
        if c.execute("INSERT OR IGNORE INTO danh_muc (khoa) VALUES (?1)", [t.khoa]).map_err(loi)? > 0 {
            for v in t.mac_dinh {
                them_vao(c, t.khoa, &gon(v))?;
            }
        }
    }
    Ok(())
}

fn them_vao(c: &Connection, khoa: &str, ten: &str) -> KetQua<i64> {
    c.execute("INSERT INTO danh_muc_gia_tri (khoa, ten) VALUES (?1,?2)", [khoa, ten]).map_err(loi)?;
    Ok(c.last_insert_rowid())
}

/// Cột SQL trả về JSON các giá trị đã chọn của thư `b`; đọc bằng `doc_da_chon`.
pub const COT_DA_CHON: &str = "(SELECT json_group_array(json_array(g.khoa, g.id, g.ten))
    FROM thu_gia_tri t JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE t.thu_id=b.id)";

pub type DanhMucCuaThu = std::collections::BTreeMap<String, Vec<DaChon>>;

pub fn doc_da_chon(json: &str) -> DanhMucCuaThu {
    let mut ds: Vec<(String, i64, String)> = serde_json::from_str(json).unwrap_or_default();
    // Cùng thứ tự với danh mục.
    ds.sort_by_key(|x| x.1);
    let mut kq = DanhMucCuaThu::new();
    for (khoa, id, ten) in ds {
        kq.entry(khoa).or_default().push(DaChon { id, ten });
    }
    kq
}

/// Tên các giá trị đã chọn, nối bằng "; ", để hiện và xuất ra ngoài.
pub fn ten_da_chon(b: &BaoLanh, khoa: &str) -> String {
    let ds = b.danh_muc.get(khoa).map(|v| v.as_slice()).unwrap_or_default();
    ds.iter().map(|x| x.ten.as_str()).collect::<Vec<_>>().join("; ")
}

/// Biểu thức SQL cho tên các giá trị của thư `b`, để sắp xếp.
pub fn bt_ten(khoa: &str) -> KetQua<String> {
    Ok(format!(
        "(SELECT group_concat(g.ten, '; ' ORDER BY g.id) FROM thu_gia_tri t
          JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE t.thu_id=b.id AND g.khoa='{}')",
        truong(khoa)?.khoa
    ))
}

/// Điều kiện SQL: thư `b` có ít nhất một giá trị trong `ids`; id 0 là thư chưa chọn giá trị nào.
pub fn dk_loc(khoa: &str, ids: &[i64]) -> KetQua<String> {
    let khoa = truong(khoa)?.khoa;
    let so: Vec<String> = ids.iter().map(|x| x.to_string()).collect();
    let co = format!("b.id IN (SELECT thu_id FROM thu_gia_tri WHERE gia_tri_id IN ({}))", so.join(","));
    Ok(if ids.contains(&0) {
        format!(
            "({co} OR b.id NOT IN (SELECT t.thu_id FROM thu_gia_tri t
              JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id WHERE g.khoa='{khoa}'))"
        )
    } else {
        co
    })
}

fn doc(c: &Connection, t: &Truong) -> KetQua<DanhMuc> {
    let nhieu = c
        .prepare_cached("SELECT nhieu FROM danh_muc WHERE khoa=?1")
        .and_then(|mut s| s.query_row([t.khoa], |r| r.get(0)))
        .map_err(loi)?;
    let gia_tri = c
        .prepare_cached("SELECT id, ten FROM danh_muc_gia_tri WHERE khoa=?1 ORDER BY id")
        .and_then(|mut s| {
            s.query_map([t.khoa], |r| Ok(GiaTri { id: r.get(0)?, ten: r.get(1)?, dang_dung: 0, da_xoa: 0 }))?.collect()
        })
        .map_err(loi)?;
    Ok(DanhMuc { khoa: t.khoa, ten: t.ten, nhieu, gia_tri })
}

pub fn tat_ca(c: &Connection, dem: bool) -> KetQua<Vec<DanhMuc>> {
    let mut ds = TRUONG.iter().map(|t| doc(c, t)).collect::<KetQua<Vec<_>>>()?;
    if !dem {
        return Ok(ds);
    }
    let dem_theo = |bang: &str| -> KetQua<HashMap<i64, i64>> {
        c.prepare(&format!(
            "SELECT gia_tri_id, COUNT(*) FROM thu_gia_tri WHERE thu_id IN (SELECT id FROM {bang}) GROUP BY 1"
        ))
        .map_err(loi)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)
    };
    let (so, xoa) = (dem_theo("bao_lanh")?, dem_theo("luu_tru")?);
    for g in ds.iter_mut().flat_map(|d| &mut d.gia_tri) {
        g.dang_dung = so.get(&g.id).copied().unwrap_or(0);
        g.da_xoa = xoa.get(&g.id).copied().unwrap_or(0);
    }
    Ok(ds)
}

fn chua_trung(d: &DanhMuc, ten: &str, tru: i64) -> KetQua<()> {
    match d.gia_tri.iter().find(|g| g.id != tru && cung_ten(&g.ten, ten)) {
        Some(g) => Err(format!("Đã có giá trị \"{}\"", g.ten)),
        None => Ok(()),
    }
}

pub fn them(c: &Connection, khoa: &str, ten: &str) -> KetQua<i64> {
    let d = doc(c, truong(khoa)?)?;
    let ten = kiem_tra_ten(ten)?;
    chua_trung(&d, &ten, 0)?;
    them_vao(c, khoa, &ten)
}

fn tim(c: &Connection, id: i64) -> KetQua<(&'static Truong, String)> {
    let (khoa, ten): (String, String) = c
        .query_row("SELECT khoa, ten FROM danh_muc_gia_tri WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .map_err(loi)?
        .ok_or("Giá trị này không còn trong danh mục")?;
    Ok((truong(&khoa)?, ten))
}

/// Thư chỉ giữ id nên đổi tên ở đây là mọi thư đang dùng đều hiện tên mới.
pub fn doi_ten(c: &Connection, id: i64, ten: &str) -> KetQua<()> {
    let (t, _) = tim(c, id)?;
    let ten = kiem_tra_ten(ten)?;
    chua_trung(&doc(c, t)?, &ten, id)?;
    c.execute("UPDATE danh_muc_gia_tri SET ten=?2 WHERE id=?1", params![id, ten]).map(|_| ()).map_err(loi)
}

/// Chặn thao tác nếu còn thư có id khớp điều kiện, nêu tối đa 2 thư (Số HĐ - Số thư bảo lãnh).
fn chan_neu_dung(c: &Connection, thu: &str, ly_do: &str) -> KetQua<()> {
    let dem = |bang: &str| -> KetQua<i64> {
        c.query_row(&format!("SELECT COUNT(*) FROM {bang} WHERE id IN ({thu})"), [], |r| r.get(0)).map_err(loi)
    };
    let (so, xoa) = (dem("bao_lanh")?, dem("luu_tru")?);
    if so + xoa == 0 {
        return Ok(());
    }
    let mut vd: Vec<String> = c
        .prepare(&format!(
            "SELECT so_hd, so_thu, 0 FROM bao_lanh WHERE id IN ({thu})
             UNION ALL SELECT so_hd, so_thu, 1 FROM luu_tru WHERE id IN ({thu}) LIMIT 2"
        ))
        .map_err(loi)?
        .query_map([], |r| {
            let (hd, thu, da_xoa): (String, String, bool) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let hd = if hd.is_empty() { "chưa có số HĐ" } else { &hd };
            let thu = if thu.is_empty() { "chưa có số thư" } else { &thu };
            Ok(format!("({hd} - {thu}{})", if da_xoa { ", ở trang Đã xóa" } else { "" }))
        })
        .map_err(loi)?
        .collect::<Result<_, _>>()
        .map_err(loi)?;
    if so + xoa > 2 {
        vd.push("...".into());
    }
    let them = if xoa > 0 {
        " Thư ở trang Đã xóa cần khôi phục để sửa, hoặc xóa vĩnh viễn."
    } else {
        ""
    };
    Err(format!("{ly_do} {} thư bảo lãnh: {}.{them}", so + xoa, vd.join(", ")).replace("....", "..."))
}

pub fn xoa(c: &Connection, id: i64) -> KetQua<()> {
    let (_, ten) = tim(c, id)?;
    chan_neu_dung(
        c,
        &format!("SELECT thu_id FROM thu_gia_tri WHERE gia_tri_id={id}"),
        &format!("Không xóa được. \"{ten}\" đang được dùng trong"),
    )?;
    c.execute("DELETE FROM danh_muc_gia_tri WHERE id=?1", [id]).map(|_| ()).map_err(loi)
}

pub fn dat_kieu(c: &Connection, khoa: &str, nhieu: bool) -> KetQua<()> {
    let khoa = truong(khoa)?.khoa;
    if !nhieu {
        chan_neu_dung(
            c,
            &format!(
                "SELECT t.thu_id FROM thu_gia_tri t JOIN danh_muc_gia_tri g ON g.id=t.gia_tri_id
                 WHERE g.khoa='{khoa}' GROUP BY t.thu_id HAVING COUNT(*)>1"
            ),
            "Chưa chuyển sang chọn một được. Đang có nhiều giá trị trong",
        )?;
    }
    c.execute("UPDATE danh_muc SET nhieu=?2 WHERE khoa=?1", params![khoa, nhieu]).map(|_| ()).map_err(loi)
}

/// Ghi các giá trị đã chọn của một thư. Giá trị phải có trong danh mục và đúng kiểu chọn một
/// hay chọn nhiều; tên gửi kèm chỉ dùng cho giá trị mới của Excel (id 0).
pub fn luu(c: &Connection, thu_id: i64, b: &BaoLanh) -> KetQua<()> {
    let mut ids: Vec<i64> = vec![];
    for t in TRUONG {
        let Some(chon) = b.danh_muc.get(t.khoa).filter(|v| !v.is_empty()) else { continue };
        let d = doc(c, t)?;
        let mut cua_truong: Vec<i64> = vec![];
        for x in chon {
            let g = d.gia_tri.iter().find(|g| if x.id == 0 { cung_ten(&g.ten, &x.ten) } else { g.id == x.id });
            let g = g.ok_or_else(|| format!("{} \"{}\" không còn trong trang Danh mục", t.ten, x.ten))?;
            if !cua_truong.contains(&g.id) {
                cua_truong.push(g.id);
            }
        }
        chi_mot(&d, &cua_truong.iter().filter_map(|i| d.gia_tri.iter().find(|g| g.id == *i)).map(|g| g.ten.clone()).collect::<Vec<_>>())?;
        ids.extend(cua_truong);
    }
    c.prepare_cached("DELETE FROM thu_gia_tri WHERE thu_id=?1").and_then(|mut s| s.execute([thu_id])).map_err(loi)?;
    for id in ids {
        c.prepare_cached("INSERT INTO thu_gia_tri (thu_id, gia_tri_id) VALUES (?1,?2)")
            .and_then(|mut s| s.execute([thu_id, id]))
            .map_err(loi)?;
    }
    Ok(())
}

fn chi_mot(d: &DanhMuc, ds: &[String]) -> KetQua<()> {
    if ds.len() > 1 && !d.nhieu {
        return Err(format!("{} chỉ được chọn một giá trị, đang có: {}", d.ten, ds.join("; ")));
    }
    Ok(())
}

/// Đối chiếu một ô Excel với danh mục, không phân biệt hoa thường và dấu. Giá trị lạ có id 0
/// để `gia_tri_moi` báo cho người dùng.
pub fn khop_excel(dm: &[DanhMuc], khoa: &str, o: &str, b: &mut BaoLanh) -> KetQua<()> {
    let Some(d) = dm.iter().find(|d| d.khoa == khoa) else { return Ok(()) };
    let ds = tach(o);
    chi_mot(d, &ds)?;
    let mut chon: Vec<DaChon> = vec![];
    for v in ds {
        let co = d
            .gia_tri
            .iter()
            .find(|g| cung_ten(&g.ten, &v))
            .or_else(|| d.gia_tri.iter().find(|g| rut_gon(&g.ten) == rut_gon(&v)));
        let x = match co {
            Some(g) => DaChon { id: g.id, ten: g.ten.clone() },
            None => DaChon { id: 0, ten: kiem_tra_ten(&v).map_err(|e| format!("{}: {e}", d.ten))? },
        };
        if !chon.contains(&x) {
            chon.push(x);
        }
    }
    if !chon.is_empty() {
        b.danh_muc.insert(khoa.into(), chon);
    }
    Ok(())
}

/// Giá trị trong các bản ghi sắp nhập mà danh mục chưa có: (danh mục, giá trị).
pub fn gia_tri_moi(ds: &[BaoLanh]) -> Vec<(String, String)> {
    let mut moi: Vec<(String, String)> = vec![];
    for (khoa, chon) in ds.iter().flat_map(|b| &b.danh_muc) {
        for x in chon.iter().filter(|x| x.id == 0) {
            if !moi.iter().any(|(k, t)| k == khoa && cung_ten(t, &x.ten)) {
                moi.push((khoa.clone(), x.ten.clone()));
            }
        }
    }
    moi
}

/// Thêm vào danh mục các giá trị mới của file Excel mà người dùng đã đồng ý nhập.
pub fn them_tu_excel(c: &Connection, ds: &[BaoLanh]) -> KetQua<()> {
    for (khoa, ten) in gia_tri_moi(ds) {
        let d = doc(c, truong(&khoa)?)?;
        if !d.gia_tri.iter().any(|g| cung_ten(&g.ten, &ten)) {
            them(c, &khoa, &ten)?;
        }
    }
    Ok(())
}

pub fn ten_danh_muc(khoa: &str) -> &'static str {
    truong(khoa).map_or("", |t| t.ten)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    const K: &str = LOAI_BAO_LANH;

    fn kho() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::khoi_tao(&c).unwrap();
        c
    }
    fn chon(ds: &[(i64, &str)]) -> DanhMucCuaThu {
        [(K.to_string(), ds.iter().map(|(id, t)| DaChon { id: *id, ten: t.to_string() }).collect())].into()
    }
    fn bl(hd: &str) -> BaoLanh {
        BaoLanh { so_hd: hd.into(), so_thu: format!("T-{hd}"), ngay_het_han: "2027-01-20".into(), ..Default::default() }
    }
    /// Lưu thư với các giá trị cho sẵn theo tên.
    fn luu_ten(c: &mut Connection, id: i64, hd: &str, loai: &[&str]) -> KetQua<i64> {
        let ds: Vec<(i64, &str)> = loai.iter().map(|t| (id_cua(c, t), *t)).collect();
        db::luu(c, &BaoLanh { id, danh_muc: chon(&ds), ..bl(hd) }, "2027-01-01T08:00")
    }
    fn ten(c: &Connection) -> Vec<String> {
        tat_ca(c, false).unwrap()[0].gia_tri.iter().map(|g| g.ten.clone()).collect()
    }
    /// Giá trị lạ trả về id không tồn tại.
    fn id_cua(c: &Connection, t: &str) -> i64 {
        tat_ca(c, false).unwrap()[0].gia_tri.iter().find(|g| g.ten == t).map_or(999, |g| g.id)
    }
    fn loai(c: &Connection) -> Vec<String> {
        let mut ds: Vec<_> = db::danh_sach(c).unwrap().iter().map(|b| format!("{}:{}", b.so_hd, ten_da_chon(b, K))).collect();
        ds.sort();
        ds
    }
    fn so_lien_ket(c: &Connection) -> i64 {
        c.query_row("SELECT COUNT(*) FROM thu_gia_tri", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn mac_dinh_va_khong_tu_quay_lai() {
        let c = kho();
        assert_eq!(ten(&c), ["BL tạm ứng", "BL thực hiện hợp đồng", "BL bảo hành"]);
        assert!(!tat_ca(&c, false).unwrap()[0].nhieu);
        xoa(&c, id_cua(&c, "BL bảo hành")).unwrap();
        db::khoi_tao(&c).unwrap();
        assert_eq!(ten(&c), ["BL tạm ứng", "BL thực hiện hợp đồng"]);
    }

    /// Sổ của bản cũ, còn lưu loại bảo lãnh dạng chữ.
    fn so_cu(them: &str) -> Connection {
        let c = Connection::open_in_memory().unwrap();
        db::tao_bang_goc(&c).unwrap();
        for (bang, id, loai) in [
            ("bao_lanh", 1, "bl TẠM ứng"),
            ("bao_lanh", 2, "BL dự thầu"),
            ("bao_lanh", 3, ""),
            ("luu_tru", 4, "BL khác"),
            ("luu_tru", 5, "BL dự thầu"),
        ] {
            let (cot, gt) = if bang == "luu_tru" { (", xoa_luc, nhac", ",'2027-01-01T08:00','[]'") } else { ("", "") };
            c.execute_batch(&format!(
                "INSERT INTO {bang} (id, so_hd, khach_hang, du_an, loai_bao_lanh, ngan_hang, so_thu, gia_tri,
                    ty_le_ky_quy, ngay_het_han, can_gia_han, ghi_chu, emails{cot})
                 VALUES ({id},'{id}','','','{loai}','','T{id}',5,0,'2027-01-20',0,'','[]'{gt});"
            ))
            .unwrap();
        }
        c.execute_batch(them).unwrap();
        c
    }

    #[test]
    fn nang_cap_so_chua_co_danh_muc() {
        let mut c = so_cu("");
        db::khoi_tao(&c).unwrap();
        assert_eq!(ten(&c)[3..], ["BL dự thầu", "BL khác"]);
        assert_eq!(loai(&c), ["1:BL tạm ứng", "2:BL dự thầu", "3:"]);
        assert_eq!(so_lien_ket(&c), 4);
        let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
        // Mở lại không chạy lần nữa; thư đã xóa khôi phục vẫn đủ loại.
        db::khoi_tao(&c).unwrap();
        db::khoi_phuc(&mut c, &[4, 5], "2027-01-02T08:00").unwrap();
        assert_eq!(loai(&c)[3..], ["4:BL khác", "5:BL dự thầu"]);
    }

    #[test]
    fn nang_cap_so_da_co_danh_muc_chon_nhieu() {
        let c = so_cu(
            "CREATE TABLE danh_muc (khoa TEXT PRIMARY KEY, nhieu INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE danh_muc_gia_tri (id INTEGER PRIMARY KEY AUTOINCREMENT,
                khoa TEXT NOT NULL REFERENCES danh_muc(khoa), ten TEXT NOT NULL, UNIQUE (khoa, ten));
             INSERT INTO danh_muc VALUES ('loai_bao_lanh', 1);
             INSERT INTO danh_muc_gia_tri (id, khoa, ten) VALUES (7,'loai_bao_lanh','BL dự thầu'),(9,'loai_bao_lanh','BL khác');
             UPDATE bao_lanh SET loai_bao_lanh='BL khác; BL dự thầu' WHERE id=3;
             UPDATE bao_lanh SET loai_bao_lanh='' WHERE id=1;",
        );
        db::khoi_tao(&c).unwrap();
        // Giữ id cũ, không thêm lại giá trị mặc định đã bị xóa.
        assert_eq!((ten(&c), id_cua(&c, "BL khác")), (vec!["BL dự thầu".to_string(), "BL khác".into()], 9));
        assert!(tat_ca(&c, false).unwrap()[0].nhieu);
        assert_eq!(loai(&c), ["1:", "2:BL dự thầu", "3:BL dự thầu; BL khác"]);
    }

    #[test]
    fn nang_cap_hong_thi_giu_nguyen_va_khong_mo_file_moi_hon() {
        // Trigger trùng tên làm bước cuối hỏng, sau khi đã bỏ cột cũ.
        let c = so_cu("CREATE TRIGGER luu_tru_don_gia_tri AFTER DELETE ON luu_tru BEGIN SELECT 1; END;");
        assert!(db::khoi_tao(&c).is_err());
        let v: String = c.query_row("SELECT loai_bao_lanh FROM bao_lanh WHERE id=2", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "BL dự thầu");
        c.execute_batch("DROP TRIGGER luu_tru_don_gia_tri").unwrap();
        db::khoi_tao(&c).unwrap();
        assert_eq!(loai(&c)[1], "2:BL dự thầu");
        c.execute_batch("PRAGMA user_version=99").unwrap();
        assert!(db::khoi_tao(&c).unwrap_err().contains("mới hơn"));
    }

    #[test]
    fn mo_file_cu_co_sao_luu_mot_lan() {
        let tm = std::env::temp_dir().join(format!("tbl_nang_cap_{}", std::process::id()));
        std::fs::create_dir_all(&tm).unwrap();
        let f = tm.join("du-lieu.db");
        so_cu("").execute("VACUUM INTO ?1", [f.to_string_lossy()]).unwrap();
        let so_file = || std::fs::read_dir(&tm).unwrap().count();
        drop(db::mo(&f).unwrap());
        assert_eq!(so_file(), 2);
        drop(db::mo(&f).unwrap());
        assert_eq!(so_file(), 2);
        let sao = std::fs::read_dir(&tm).unwrap().map(|x| x.unwrap().path()).find(|p| *p != f).unwrap();
        let n: i64 = Connection::open(sao)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM bao_lanh WHERE loai_bao_lanh='BL dự thầu'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        std::fs::remove_dir_all(&tm).unwrap();
    }

    #[test]
    fn xoa_bi_chan_ke_ca_ban_ghi_da_xoa() {
        let mut c = kho();
        let v = id_cua(&c, "BL bảo hành");
        let a = luu_ten(&mut c, 0, "HD1", &["BL bảo hành"]).unwrap();
        let e = xoa(&c, v).unwrap_err();
        assert!(e.contains("1 thư bảo lãnh: (HD1 - T-HD1).") && !e.contains("..."), "{e}");
        db::xoa(&mut c, &[a], "2027-01-02T08:00").unwrap();
        assert!(xoa(&c, v).unwrap_err().contains("(HD1 - T-HD1, ở trang Đã xóa)"));
        let x = luu_ten(&mut c, 0, "HD2", &["BL bảo hành"]).unwrap();
        let y = luu_ten(&mut c, 0, "HD3", &["BL bảo hành"]).unwrap();
        let e = xoa(&c, v).unwrap_err();
        assert!(e.contains("3 thư bảo lãnh: (HD2 - T-HD2), (HD3 - T-HD3), ... Thư ở"), "{e}");
        // Kể cả bỏ qua bước kiểm tra, SQLite vẫn không cho xóa.
        assert!(c.execute("DELETE FROM danh_muc_gia_tri WHERE id=?1", [v]).is_err());
        db::xoa(&mut c, &[x, y], "2027-01-02T08:00").unwrap();
        db::xoa_vinh_vien(&mut c, &[a, x]).unwrap();
        assert_eq!(so_lien_ket(&c), 1);
        db::don_luu_tru(&c, "2027-03-02T08:00").unwrap();
        assert_eq!(so_lien_ket(&c), 0);
        xoa(&c, v).unwrap();
    }

    #[test]
    fn chon_mot_chon_nhieu() {
        let mut c = kho();
        assert!(luu_ten(&mut c, 0, "1", &["BL tạm ứng", "BL bảo hành"]).unwrap_err().contains("chỉ được chọn một"));
        assert!(luu_ten(&mut c, 0, "1", &["Lạ"]).unwrap_err().contains("\"Lạ\" không còn trong trang Danh mục"));
        assert!(db::danh_sach(&c).unwrap().is_empty());
        dat_kieu(&c, K, true).unwrap();
        let a = luu_ten(&mut c, 0, "1", &["BL bảo hành", "BL tạm ứng", "BL bảo hành"]).unwrap();
        assert_eq!(loai(&c), ["1:BL tạm ứng; BL bảo hành"]);
        let x = luu_ten(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        db::xoa(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let d = &tat_ca(&c, true).unwrap()[0];
        assert_eq!(d.gia_tri.iter().map(|g| (g.dang_dung, g.da_xoa)).collect::<Vec<_>>(), [(1, 0), (0, 0), (1, 1)]);
        assert!(dat_kieu(&c, K, false).unwrap_err().contains("(1 - T-1)"));
        luu_ten(&mut c, a, "1", &["BL tạm ứng"]).unwrap();
        dat_kieu(&c, K, false).unwrap();
        luu_ten(&mut c, a, "1", &[]).unwrap();
        assert_eq!(loai(&c), ["1:"]);
    }

    #[test]
    fn loc_va_sap_xep() {
        let mut c = kho();
        dat_kieu(&c, K, true).unwrap();
        let (tu, bh) = (id_cua(&c, "BL tạm ứng"), id_cua(&c, "BL bảo hành"));
        luu_ten(&mut c, 0, "1", &["BL tạm ứng", "BL bảo hành"]).unwrap();
        let x = luu_ten(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        luu_ten(&mut c, 0, "3", &["BL bảo hành"]).unwrap();
        luu_ten(&mut c, 0, "4", &[]).unwrap();
        db::xoa(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let xem = |tab: &str, sap: &str, giam: bool, chon: Option<Vec<i64>>| {
            let loc = [("loai".to_string(), db::Loc { chon, ..Default::default() })].into();
            let q = db::TruyVan { tab: tab.into(), loc, so_dong: 10, sap: sap.into(), giam, ..Default::default() };
            let r = db::trang_danh_sach(&c, &q, "2027-01-02T08:00").unwrap();
            assert_eq!(r.tong as usize, r.dong.len());
            assert_eq!(db::loc_ids(&c, &q, "2027-01-02T08:00").unwrap().len(), r.dong.len());
            r.dong.into_iter().map(|b| b.so_hd).collect::<Vec<_>>().join("")
        };
        let con = |ds: &[i64]| xem("con", "so_hd", false, Some(ds.to_vec()));
        assert_eq!(xem("con", "so_hd", false, None), "134");
        assert_eq!([con(&[]), con(&[0]), con(&[tu]), con(&[bh]), con(&[bh, tu]), con(&[tu, 0])], ["", "4", "1", "13", "13", "14"]);
        assert_eq!([xem("xoa", "", false, Some(vec![bh])), xem("xoa", "", false, Some(vec![tu, 0]))], ["2", ""]);
        // Trống luôn nằm cuối.
        assert_eq!([xem("con", "loai", false, None), xem("con", "loai", true, None)], ["314", "134"]);
    }

    #[test]
    fn them_va_doi_ten() {
        let mut c = kho();
        assert!(them(&c, K, " bl  TẠM ứng ").unwrap_err().contains("Đã có"));
        assert!(them(&c, K, "  ").is_err() && them(&c, K, "a;b").is_err() && them(&c, "so_hd; DROP", "x").is_err());
        luu_ten(&mut c, 0, "1", &["BL bảo hành"]).unwrap();
        let x = luu_ten(&mut c, 0, "2", &["BL bảo hành"]).unwrap();
        db::xoa(&mut c, &[x], "2027-01-02T08:00").unwrap();
        let v = id_cua(&c, "BL bảo hành");
        assert!(doi_ten(&c, v, "BL TẠM ỨNG").is_err());
        doi_ten(&c, v, "Bảo hành").unwrap();
        db::khoi_phuc(&mut c, &[x], "2027-01-03T08:00").unwrap();
        assert_eq!(loai(&c), ["1:Bảo hành", "2:Bảo hành"]);
    }

    #[test]
    fn nhap_excel() {
        let mut c = kho();
        let dm = tat_ca(&c, false).unwrap();
        let mut ds = [bl("1"), bl("2"), bl("3"), bl("4")];
        for (b, o) in ds.iter_mut().zip(["bl tam ung", "BL dự thầu", "bl DỰ thầu", ""]) {
            khop_excel(&dm, K, o, b).unwrap();
        }
        assert_eq!(ds[0].danh_muc, chon(&[(1, "BL tạm ứng")]));
        assert!(khop_excel(&dm, K, "A; B", &mut bl("5")).is_err());
        assert_eq!(gia_tri_moi(&ds), [(K.to_string(), "BL dự thầu".to_string())]);
        db::luu_nhieu(&mut c, &ds, "2027-01-01T08:00").unwrap();
        assert_eq!(loai(&c), ["1:BL tạm ứng", "2:BL dự thầu", "3:BL dự thầu", "4:"]);
        assert_eq!(ten(&c).len(), 4);
    }
}
