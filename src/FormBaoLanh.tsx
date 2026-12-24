import { useEffect, useState } from "react";
import { type BaoLanh, type DanhMuc, type Nhac, canhBaoHan, doiLichTheoHan, goi, hienSo, hienTyLe, homNay, isoGio, kyQuy, lichMacDinh, ngayChu, nhacMoi } from "./api";
import { HopThoai, LOI_FORM, ODanhMuc, OEmail, OGio, ONgay, Truong, toiOSai } from "./chung";
import { HopXoa } from "./HopXoa";

export const banGhiMoi = (): BaoLanh => ({
  id: 0, so_hd: "", khach_hang: "", du_an: "", danh_muc: {}, ngan_hang: "", so_thu: "",
  ngay_phat_hanh: null, gia_tri: 0, ty_le_ky_quy: 0, ngay_het_han: "", can_gia_han: false,
  ngay_nhac_gia_han: null, ghi_chu: "", emails: [], nhac: [], xoa_luc: null,
});

const TT_MAIL: Record<string, string> = {
  cho: "chờ gửi", da_gui: "đã gửi", loi: "lỗi, sẽ gửi lại", that_bai: "gửi thất bại", gop: "gộp vào lần sau", bo_qua: "bỏ qua",
};
const TT_DIALOG: Record<string, string> = {
  cho: "chờ hiện", dang_hien: "đang hiện", nhac_lai: "hẹn nhắc lại", da_xem: "đã xem", gop: "gộp vào lần sau", bo_qua: "bỏ qua",
};

/** Thư đã xóa thì không gửi hay hiện tiếp nữa. */
const TT_MAIL_XOA: Record<string, string> = { ...TT_MAIL, cho: "chưa gửi", loi: "gửi lỗi" };
const TT_DIALOG_XOA: Record<string, string> = { ...TT_DIALOG, cho: "chưa hiện", dang_hien: "đã hiện", nhac_lai: "đã hiện" };

/** Lịch của thư đã xóa được cất riêng nên không còn id. */
function trangThai(n: Nhac, daXoa: boolean) {
  const daLuu = n.id || daXoa;
  if (daLuu && n.mail_tt === "bo_qua") return "Đã qua khi lưu, không nhắc";
  if (daLuu && !(n.mail_tt === "cho" && n.dialog_tt === "cho"))
    return `Mail: ${(daXoa ? TT_MAIL_XOA : TT_MAIL)[n.mail_tt]} · Thông báo: ${(daXoa ? TT_DIALOG_XOA : TT_DIALOG)[n.dialog_tt]}`;
  if (daXoa) return "Ngừng nhắc vì thư đã xóa";
  return n.thoi_diem <= isoGio(new Date()) && !n.id ? "Đã qua, sẽ không nhắc" : "Chờ đến giờ";
}

const duGio = (n: Nhac) => /^\d{4}-\d\d-\d\dT\d\d:\d\d$/.test(n.thoi_diem);
/** Khớp với GHI_CHU_TOI_DA trong db.rs. */
const GHI_CHU_TOI_DA = 1000;

/** Mỗi dòng lịch có khóa riêng để bỏ một dòng không làm lẫn ô nhập của dòng khác. */
type Dong = Nhac & { khoa: number };
let soKhoa = 0;
const dong = (n: Nhac): Dong => ({ ...n, khoa: ++soKhoa });

/** Thêm và sửa. Thư đã xóa (có `xoa_luc`) thì chỉ xem. */
export function FormBaoLanh(p: { banDau: BaoLanh; emailMacDinh: string[]; bao: (s: string) => void; onDong: () => void; onXoa?: () => void }) {
  const chiXem = p.banDau.xoa_luc !== null;
  const [b, setB] = useState(p.banDau);
  const [lich, setLich] = useState(() => p.banDau.nhac.map(dong));
  const [lichGoc, setLichGoc] = useState(p.banDau.ngay_het_han);
  const [tyLe, setTyLe] = useState(String(p.banDau.ty_le_ky_quy));
  /** Ô có chuỗi không đọc được; ô đó tự hiện lỗi của nó. */
  const [hong, setHong] = useState<Record<string, boolean>>({});
  /** Ô đã rời đi nên được phép hiện lỗi. */
  const [cham, setCham] = useState<Record<string, boolean>>({});
  const [daBam, setDaBam] = useState(false);
  const [loiLuu, setLoiLuu] = useState("");
  const [hoiKhongLich, setHoiKhongLich] = useState(false);
  const [hoiXoa, setHoiXoa] = useState(false);
  const [dangLuu, setDangLuu] = useState(false);
  const [danhMuc, setDanhMuc] = useState<DanhMuc[]>([]);
  const [goiY, setGoiY] = useState<Record<string, string[]>>({});
  useEffect(() => {
    goi<typeof goiY>("goi_y").then(setGoiY, () => {});
    goi<DanhMuc[]>("ds_danh_muc", { dem: false }).then(setDanhMuc, (e) => setLoiLuu(`Không đọc được danh mục: ${e}`));
  }, []);

  const dat = (x: Partial<BaoLanh>) => setB((c) => ({ ...c, ...x }));
  const datHong = (k: string) => (s: boolean) => setHong((c) => (!!c[k] === s ? c : { ...c, [k]: s }));

  const tl = Number(tyLe.trim().replace(",", ".") || 0);
  const tlDung = tl >= 0 && tl <= 100;
  const loi: Record<string, string> = {};
  if (![b.so_hd, b.khach_hang, b.so_thu].some((s) => s.trim()))
    loi.so_hd = "Nhập ít nhất một trong các mục: Số HĐ, Khách hàng, Số thư bảo lãnh";
  if (!tlDung) loi.ty_le = "Tỷ lệ ký quỹ phải là số từ 0 đến 100";
  if (!b.ngay_het_han && !hong.het_han) loi.het_han = "Chưa nhập ngày hết hạn";
  if (b.ngay_phat_hanh && b.ngay_het_han && b.ngay_phat_hanh > b.ngay_het_han)
    loi.phat_hanh = "Ngày phát hành đang sau ngày hết hạn";
  const daiGhiChu = [...b.ghi_chu.trim()].length;
  const demGhiChu = `${hienSo(daiGhiChu)}/${hienSo(GHI_CHU_TOI_DA)} ký tự`;
  if (daiGhiChu > GHI_CHU_TOI_DA) loi.ghi_chu = `Ghi chú quá dài: ${demGhiChu}`;
  const lichHong = lich.some((n) => !duGio(n));
  const coLoi = Object.keys(loi).length > 0 || Object.values(hong).some(Boolean) || lichHong;
  const xem = (k: string) => (daBam || cham[k] ? loi[k] : undefined);
  const roi = (k: string) => ({ onBlur: () => setCham((c) => ({ ...c, [k]: true })) });

  const chu = (k: "so_hd" | "khach_hang" | "du_an" | "ngan_hang" | "so_thu", nhan: string) => (
    <Truong nhan={nhan} loi={daBam ? loi[k] : undefined}>
      <input value={b[k]} list={`ds-${k}`} onChange={(e) => dat({ [k]: e.target.value })} />
    </Truong>
  );

  const doiHetHan = (iso: string | null) => {
    // Lịch đang đúng mặc định thì dời theo ngày hết hạn mới.
    const lichMoi = iso && lich.length && lichGoc && doiLichTheoHan(lich, lichGoc, iso);
    if (lichMoi) setLich(lichMoi.map(dong));
    if (iso) setLichGoc(iso);
    dat({ ngay_het_han: iso ?? "" });
  };
  const datMacDinh = () => {
    // Giữ trạng thái của những mốc đã có.
    setLich(lichMacDinh(b.ngay_het_han).map((n) => lich.find((x) => x.thoi_diem === n.thoi_diem) ?? dong(n)));
    setLichGoc(b.ngay_het_han);
  };

  const luu = async (boQuaLich = false) => {
    setLoiLuu("");
    setDaBam(true);
    if (coLoi) return toiOSai();
    if (!lich.length && b.ngay_het_han >= homNay() && !boQuaLich) return setHoiKhongLich(true);
    setDangLuu(true);
    try {
      await goi("luu_bao_lanh", { b: { ...b, ty_le_ky_quy: tl, nhac: lich } });
      p.onDong();
    } catch (e) {
      setLoiLuu(`Không lưu được: ${e}`);
      setDangLuu(false);
    }
  };

  const canhBao = !chiXem && b.ngay_het_han && canhBaoHan(b.ngay_het_han);

  return (
    <HopThoai
      tieuDe={chiXem ? "Chi tiết thư bảo lãnh đã xóa" : b.id ? "Sửa thư bảo lãnh" : "Thêm thư bảo lãnh"}
      rong={860}
      giuKhiEsc={!chiXem}
      onDong={p.onDong}
      loi={daBam && coLoi ? LOI_FORM : loiLuu}
      nut={
        chiXem ? (
          <button onClick={p.onDong}>Đóng</button>
        ) : (
          <>
            {b.id > 0 && <button className="do" disabled={dangLuu} onClick={() => setHoiXoa(true)}>Xóa</button>}
            <button onClick={p.onDong}>Hủy</button>
            <button className="chinh" disabled={dangLuu} onClick={() => luu()}>Lưu</button>
          </>
        )
      }
    >
      <fieldset className="khung-form" disabled={chiXem}>
      {(["khach_hang", "du_an", "ngan_hang"] as const).map((k) => (
        <datalist key={k} id={`ds-${k}`}>
          {goiY[k]?.map((v) => <option key={v} value={v} />)}
        </datalist>
      ))}
      <h3>Thông tin HĐ làm bảo lãnh</h3>
      <div className="luoi">
        {chu("so_hd", "Số HĐ")}
        {chu("khach_hang", "Khách hàng")}
        {chu("du_an", "Dự án")}
      </div>

      <h3>Thông tin thư bảo lãnh phát hành</h3>
      <div className="luoi">
        <ODanhMuc
          nhan="Loại bảo lãnh"
          dm={danhMuc.find((d) => d.khoa === "loai_bao_lanh")}
          giaTri={b.danh_muc.loai_bao_lanh ?? []}
          onDoi={(s) => dat({ danh_muc: { ...b.danh_muc, loai_bao_lanh: s } })}
        />
        {chu("ngan_hang", "Ngân hàng phát hành")}
        {chu("so_thu", "Số thư bảo lãnh")}
        <Truong nhan="Ngày phát hành" loi={loi.phat_hanh} goiY={b.ngay_phat_hanh && ngayChu(b.ngay_phat_hanh)}>
          <ONgay giaTri={b.ngay_phat_hanh} onDoi={(d) => dat({ ngay_phat_hanh: d })} onSai={datHong("phat_hanh")} />
        </Truong>
        <Truong nhan="Giá trị">
          <input
            className="so"
            inputMode="numeric"
            value={b.gia_tri ? hienSo(b.gia_tri) : ""}
            placeholder="0"
            onChange={(e) => dat({ gia_tri: Number(e.target.value.replace(/\D/g, "").slice(0, 15)) })}
          />
        </Truong>
        <Truong
          nhan="Tỷ lệ ký quỹ (%)"
          loi={xem("ty_le")}
          goiY={tlDung && `Số tiền ký quỹ: ${hienSo(kyQuy({ gia_tri: b.gia_tri, ty_le_ky_quy: tl }))} (${hienTyLe(tl)})`}
        >
          <input className="so" inputMode="decimal" value={tyLe} onChange={(e) => setTyLe(e.target.value)} {...roi("ty_le")} />
        </Truong>
      </div>

      <h3>Thông tin gia hạn</h3>
      <div className="luoi">
        <Truong nhan="Ngày hết hạn" batBuoc loi={xem("het_han")} goiY={b.ngay_het_han && <>{ngayChu(b.ngay_het_han)}{canhBao && <span className="loi con-han">{canhBao}</span>}</>}>
          <span {...roi("het_han")}>
            <ONgay giaTri={b.ngay_het_han || null} onDoi={doiHetHan} onSai={datHong("het_han")} />
          </span>
        </Truong>
        <label className="chon">
          <input type="checkbox" checked={b.can_gia_han} onChange={(e) => dat({ can_gia_han: e.target.checked })} />
          Có phải gia hạn
        </label>
      </div>

      <h3>Lịch nhắc</h3>
      <div className="hang">
        <button type="button" disabled={!b.ngay_het_han} title={b.ngay_het_han ? "" : "Nhập ngày hết hạn trước"} onClick={datMacDinh}>
          Đặt mặc định 3 lần nhắc
        </button>
        <button type="button" onClick={() => setLich([...lich, dong(nhacMoi(`${b.ngay_het_han || homNay()}T09:00`))])}>
          Thêm lần nhắc
        </button>
        <small>Mặc định: 09:00 trước ngày hết hạn 12, 11 và 10 ngày.</small>
      </div>
      {lich.length > 0 && (
        <ul className="lich">
          {lich.map((n) => {
            const [d, g] = n.thoi_diem.split("T");
            const doi = (t: string) => setLich((c) => c.map((x) => (x.khoa === n.khoa ? { ...nhacMoi(t), khoa: n.khoa } : x)));
            const thieu = daBam && !duGio(n);
            return (
              <li key={n.khoa}>
                <ONgay nhan="Ngày nhắc" thieu={thieu && !d} giaTri={d || null} onDoi={(x) => doi(`${x ?? ""}T${g}`)} />
                {/* Ô type="time" bị khóa thì trình duyệt hiện thêm giây. */}
                {chiXem
                  ? <input className="gio" aria-label="Giờ nhắc" value={g} readOnly />
                  : <OGio nhan="Giờ nhắc" thieu={thieu && !g} banDau={g} onDoi={(x) => doi(`${d}T${x}`)} />}
                {thieu || !duGio(n)
                  ? <small className="loi">{thieu ? "Nhập đủ ngày và giờ nhắc" : ""}</small>
                  : <small title={n.mail_loi ?? undefined}>{trangThai(n, chiXem)}</small>}
                <button type="button" className="nhe" onClick={() => setLich(lich.filter((x) => x.khoa !== n.khoa))}>Bỏ</button>
              </li>
            );
          })}
        </ul>
      )}

      <h3>Nhận thông báo và ghi chú</h3>
      <OEmail
        nhan="Email nhận thêm"
        giaTri={b.emails}
        onDoi={(emails) => dat({ emails })}
        onSai={datHong("email")}
        goiY={
          p.emailMacDinh.length
            ? `Ngoài email mặc định trong Cấu hình (${p.emailMacDinh.join(", ")}), các email này cũng nhận thông báo.`
            : "Các email này nhận thông báo cùng với email mặc định trong Cấu hình (hiện chưa có email mặc định)."
        }
      />
      <Truong nhan="Ghi chú" loi={loi.ghi_chu} goiY={demGhiChu}>
        <textarea rows={3} value={b.ghi_chu} onChange={(e) => dat({ ghi_chu: e.target.value })} />
      </Truong>
      </fieldset>

      {hoiXoa && (
        <HopXoa
          ids={[b.id]}
          mau={[p.banDau]}
          bao={p.bao}
          onDong={() => setHoiXoa(false)}
          onXong={() => { p.onXoa?.(); p.onDong(); }}
        />
      )}
      {hoiKhongLich && (
        <HopThoai
          tieuDe="Chưa có lịch nhắc"
          onDong={() => setHoiKhongLich(false)}
          nut={
            <>
              <button onClick={() => { setHoiKhongLich(false); luu(true); }}>Vẫn lưu, không nhắc</button>
              <button className="chinh" onClick={() => { setHoiKhongLich(false); datMacDinh(); }}>Đặt mặc định 3 lần nhắc</button>
            </>
          }
        >
          <p>Thư bảo lãnh này chưa có lần nhắc nào nên sẽ không có thông báo khi gần hết hạn.</p>
        </HopThoai>
      )}
    </HopThoai>
  );
}
