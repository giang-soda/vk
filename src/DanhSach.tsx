import { open, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useRef, useState } from "react";
import {
  type BaoLanh, type CauHinh, type DaChon, type DanhMuc, type TrangDanhSach, cachNgay, canhBaoHan, goi, hienNgay, hienSo, hienTyLe, homNay, kyQuy, tenDaChon, thieuEmail, useDinhDang, useTuTai,
} from "./api";
import { HopThoai, Nut, ONgay } from "./chung";
import { FormBaoLanh, banGhiMoi } from "./FormBaoLanh";
import { HopXoa, NGAY_GIU, tenNgan } from "./HopXoa";
import { NutIcon } from "./Icon";

/** "chon": giá trị lấy từ trang Danh mục. */
type Kieu = "chu" | "ngay" | "so" | "co" | "chon";
interface Cot {
  k: string;
  ten: string;
  kieu: Kieu;
  rong: number;
  lay: (b: BaoLanh) => string | number | boolean | null;
}
const COT: Cot[] = [
  { k: "so_hd", ten: "Số HĐ", kieu: "chu", rong: 170, lay: (b) => b.so_hd },
  { k: "khach_hang", ten: "Khách hàng", kieu: "chu", rong: 130, lay: (b) => b.khach_hang },
  { k: "du_an", ten: "Dự án", kieu: "chu", rong: 130, lay: (b) => b.du_an },
  { k: "loai", ten: "Loại bảo lãnh", kieu: "chon", rong: 120, lay: (b) => tenDaChon(b, "loai_bao_lanh") },
  { k: "ngan_hang", ten: "Ngân hàng phát hành", kieu: "chu", rong: 130, lay: (b) => b.ngan_hang },
  { k: "so_thu", ten: "Số thư bảo lãnh", kieu: "chu", rong: 140, lay: (b) => b.so_thu },
  { k: "phat_hanh", ten: "Ngày phát hành", kieu: "ngay", rong: 110, lay: (b) => b.ngay_phat_hanh },
  { k: "gia_tri", ten: "Giá trị", kieu: "so", rong: 180, lay: (b) => b.gia_tri },
  { k: "ty_le", ten: "Tỷ lệ ký quỹ", kieu: "so", rong: 90, lay: (b) => b.ty_le_ky_quy },
  { k: "ky_quy", ten: "Số tiền ký quỹ", kieu: "so", rong: 180, lay: kyQuy },
  { k: "het_han", ten: "Ngày hết hạn", kieu: "ngay", rong: 110, lay: (b) => b.ngay_het_han },
  { k: "gia_han", ten: "Có phải gia hạn không", kieu: "co", rong: 100, lay: (b) => b.can_gia_han },
  { k: "nhac", ten: "Ngày nhắc gia hạn", kieu: "ngay", rong: 110, lay: (b) => b.ngay_nhac_gia_han },
  { k: "ghi_chu", ten: "Ghi chú", kieu: "chu", rong: 200, lay: (b) => b.ghi_chu },
];

/** Tiêu đề nhóm và các cột của nhóm; Ghi chú đứng riêng. */
const NHOM: [string, Cot[]][] = [
  ["Thông tin HĐ làm bảo lãnh", COT.slice(0, 3)],
  ["Thông tin thư bảo lãnh phát hành", COT.slice(3, 10)],
  ["Thông tin gia hạn", COT.slice(10, 13)],
];
const COT_XOA: Cot = { k: "xoa_luc", ten: "Ngày giờ xóa", kieu: "ngay", rong: 150, lay: (b) => b.xoa_luc && b.xoa_luc.slice(0, 10) };
const SO_DONG = 20;
/** Ngừng gõ chừng này mili giây rồi mới lọc. */
const CHO_GO = 500;
/** Số thứ tự lần đọc danh sách, luôn tăng kể cả khi giao diện tải lại; backend bỏ các lần cũ hơn. */
let lanDoc = Date.now();
/** Độ rộng cột Thao tác, vừa 3 icon. */
const COT_NUT = 116;

/** `chon`: id các giá trị danh mục, 0 là chưa chọn. */
interface Loc { chu?: string; tu?: string; den?: string; chon?: number[] }
const dangLoc = (l: Loc) => !!(l.chu || l.tu || l.den || l.chon);
interface Sap { k: string; giam: boolean }
type Tab = "con" | "het" | "xoa";
const TEN_TAB: Record<Tab, string> = { con: "HĐ còn hạn", het: "HĐ hết hạn", xoa: "Đã xóa" };

function OLoc({ c, l, chon, onDoi }: { c: Cot; l: Loc; chon: DaChon[]; onDoi: (l: Loc) => void }) {
  const k = useDinhDang();
  const [vt, setVt] = useState<{ left: number; top: number } | null>(null);
  if (c.kieu === "chu")
    return <input aria-label={`Lọc ${c.ten}`} placeholder="Lọc" value={l.chu ?? ""} onChange={(e) => onDoi({ chu: e.target.value })} />;
  if (c.kieu === "chon") return <LocDanhMuc ten={c.ten} l={l} gia_tri={chon} onDoi={onDoi} />;
  if (c.kieu === "co")
    return (
      <select aria-label={`Lọc ${c.ten}`} value={l.chu ?? ""} onChange={(e) => onDoi({ chu: e.target.value })}>
        <option value="">Tất cả</option>
        <option value="co">Có</option>
        <option value="khong">Không</option>
      </select>
    );
  const hien = (s: string) => (c.kieu === "ngay" ? hienNgay(s, k) : hienSo(Number(s)));
  const co = l.tu || l.den;
  const oSo = (phia: "tu" | "den") => (
    <input
      className="so"
      inputMode="decimal"
      value={l[phia] ? (l[phia]!.includes(".") ? l[phia] : hienSo(Number(l[phia]))) : ""}
      onChange={(e) => onDoi({ ...l, [phia]: e.target.value.replace(/[^\d.]/g, "").replace(/(\..*)\./g, "$1") })}
    />
  );
  return (
    <>
      <button
        className={co ? "loc-khoang co" : "loc-khoang"}
        aria-label={`Lọc ${c.ten}`}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setVt({ left: Math.min(r.left, window.innerWidth - 250), top: r.bottom + 4 });
        }}
      >
        {co ? `${l.tu ? hien(l.tu) : "…"} – ${l.den ? hien(l.den) : "…"}` : "Từ – đến"}
      </button>
      {vt && (
        <>
          <div className="man" onClick={() => setVt(null)} />
          <div className="bang-loc" style={vt} onKeyDown={(e) => (e.key === "Escape" || e.key === "Enter") && setVt(null)}>
            {(["tu", "den"] as const).map((phia) => (
              <label key={phia}>
                {phia === "tu" ? "Từ" : "Đến"}
                {c.kieu === "ngay" ? <ONgay giaTri={l[phia] || null} onDoi={(d) => onDoi({ ...l, [phia]: d ?? "" })} /> : oSo(phia)}
              </label>
            ))}
            <div className="hang cuoi">
              <button onClick={() => { onDoi({}); setVt(null); }}>Bỏ lọc</button>
              <button className="chinh" onClick={() => setVt(null)}>Xong</button>
            </div>
          </div>
        </>
      )}
    </>
  );
}

/** Hai hàng của bảng cũng ẩn được như cột, đứng đầu danh sách và có nền riêng. */
const HANG_TONG = "hang_tong";
const HANG_LOC = "hang_loc";
const MUC_HIEN: [string, string][] = [[HANG_TONG, "Tổng giá trị"], [HANG_LOC, "Bộ lọc"], ...COT.map((c): [string, string] => [c.k, c.ten])];

/** Lưu các cột bị ẩn chứ không lưu cột hiện, để cột thêm sau này tự hiện. */
const KHOA_COT_AN = "cot-an";
function docCotAn(): Set<string> {
  try {
    const ds: unknown = JSON.parse(localStorage.getItem(KHOA_COT_AN) ?? "[]");
    return new Set(MUC_HIEN.map(([k]) => k).filter((k) => Array.isArray(ds) && ds.includes(k)));
  } catch {
    return new Set();
  }
}

/** Nút mở bảng tick, có ô "tất cả" để tick hết hoặc bỏ tick hết. */
function BangTick(p: {
  nhan: string;
  chu: string;
  className?: string;
  tatCa: string;
  muc: [string, string][];
  /** Các mục có nền riêng. */
  noiBat?: string[];
  chon: Set<string>;
  onDoi: (chon: Set<string>) => void;
}) {
  const [vt, setVt] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const nut = useRef<HTMLButtonElement>(null);
  const so = p.muc.filter(([k]) => p.chon.has(k)).length;
  const het = so === p.muc.length;
  const doi = (k: string, co: boolean) => {
    const s = new Set(p.chon);
    co ? s.add(k) : s.delete(k);
    p.onDoi(s);
  };
  return (
    <div
      onKeyDown={(e) => {
        if (e.key !== "Escape" || !vt) return;
        setVt(null);
        nut.current?.focus();
      }}
    >
      <button
        ref={nut}
        className={`mo-cot ${p.className ?? ""}`}
        aria-label={`${p.nhan}: ${p.chu}`}
        aria-expanded={!!vt}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setVt({ left: Math.min(r.left, window.innerWidth - 240), top: r.bottom + 4, maxHeight: window.innerHeight - r.bottom - 16 });
        }}
      >
        <span>{p.chu}</span>
        <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden><path d="M1 1l4 4 4-4" /></svg>
      </button>
      {vt && (
        <>
          <div className="man" onClick={() => setVt(null)} />
          <div className="bang-loc bang-cot" role="group" aria-label={p.nhan} style={vt}>
            <label className="tat-ca">
              <input
                type="checkbox"
                autoFocus
                checked={het}
                ref={(e) => { if (e) e.indeterminate = so > 0 && !het; }}
                onChange={() => p.onDoi(new Set(het ? [] : p.muc.map(([k]) => k)))}
              />
              {p.tatCa}
            </label>
            {p.muc.map(([k, ten]) => (
              <label key={k} className={p.noiBat?.includes(k) ? "noi-bat" : undefined}>
                <input type="checkbox" checked={p.chon.has(k)} onChange={(e) => doi(k, e.target.checked)} />
                {ten}
              </label>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

function ChonCot({ an, onDoi }: { an: Set<string>; onDoi: (an: Set<string>) => void }) {
  return (
    <BangTick
      nhan="Cột hiển thị"
      chu={`Cột hiển thị${an.size ? ` (${MUC_HIEN.length - an.size}/${MUC_HIEN.length})` : ""}`}
      tatCa="Tất cả"
      muc={MUC_HIEN}
      noiBat={[HANG_TONG, HANG_LOC]}
      chon={new Set(MUC_HIEN.map(([k]) => k).filter((k) => !an.has(k)))}
      onDoi={(hien) => onDoi(new Set(MUC_HIEN.map(([k]) => k).filter((k) => !hien.has(k))))}
    />
  );
}

/** Lọc theo danh mục: tick hết là không lọc, bỏ tick hết là không hiện thư nào. */
function LocDanhMuc({ ten, l, gia_tri, onDoi }: { ten: string; l: Loc; gia_tri: DaChon[]; onDoi: (l: Loc) => void }) {
  const muc: [string, string][] = [...gia_tri.map((x): [string, string] => [String(x.id), x.ten]), ["0", "(Chưa chọn)"]];
  const tenChon = muc.filter(([k]) => l.chon?.includes(Number(k))).map(([, t]) => t);
  return (
    <BangTick
      nhan={`Lọc ${ten}`}
      chu={!l.chon ? "Tất cả" : tenChon.length === 1 ? tenChon[0] : tenChon.length ? `Đã chọn ${tenChon.length}` : "Không chọn"}
      className={l.chon ? "loc-khoang co" : "loc-khoang"}
      tatCa="Tất cả"
      muc={muc}
      chon={new Set(l.chon?.map(String) ?? muc.map(([k]) => k))}
      onDoi={(s) => onDoi(s.size === muc.length ? {} : { chon: [...s].map(Number) })}
    />
  );
}

const DauTich = () => (
  <svg className="tich" role="img" aria-label="Có" width="20" height="20" viewBox="0 0 20 20">
    <circle cx="10" cy="10" r="9" />
    <path d="M6 10.4l2.7 2.7L14 7.6" />
  </svg>
);

interface KetQuaDoc { moi: BaoLanh[]; trung: string[]; loi: string[]; gia_tri_moi: string[] }

/** Dùng chung cho trang Danh sách và trang Đã xóa (`daXoa`). */
export function DanhSach(p: { daXoa?: boolean; cauHinh: CauHinh | null; bao: (s: string, loi?: boolean, file?: string) => void }) {
  const k = useDinhDang();
  const [kq, setKq] = useState<TrangDanhSach | null>(null);
  const [mailLoi, setMailLoi] = useState({ so_luong: 0, ly_do: null as string | null });
  const [tab, setTab] = useState<Tab>(p.daXoa ? "xoa" : "con");
  const [loc, setLoc] = useState<Record<string, Loc>>({});
  /** null là thứ tự mặc định của trang. */
  const [sap, setSap] = useState<Sap | null>(null);
  const [trang, setTrang] = useState(1);
  const [soDong, setSoDong] = useState(SO_DONG);
  /** Các loại bảo lãnh trong danh mục, để lọc. */
  const [loai, setLoai] = useState<DaChon[]>([]);
  const [cotAn, setCotAn] = useState(docCotAn);
  const [danhDau, setDanhDau] = useState<Set<number>>(new Set());
  const [sua, setSua] = useState<BaoLanh | null>(null);
  const [xoa, setXoa] = useState<{ ids: number[]; mau: BaoLanh[] } | null>(null);
  /** Thư đang được hỏi tạo bản sao. */
  const [saoTu, setSaoTu] = useState<BaoLanh | null>(null);
  const [nhap, setNhap] = useState<KetQuaDoc | null>(null);
  const [macDinh, setMacDinh] = useState(true);
  const [xuat, setXuat] = useState(false);
  /** Việc đang xử lý, để khóa nút và hiện vòng xoay. */
  const [ban, setBan] = useState<"" | "nhap" | "xuat" | "sao" | "khoi_phuc">("");
  /** Lỗi hiện trong hộp thoại đang mở. */
  const [loiHop, setLoiHop] = useState("");

  const loi = (e: unknown) => p.bao(String(e), true);
  const lam = async (viec: Exclude<typeof ban, "">, f: () => Promise<void>, khiLoi: (e: string) => void = loi) => {
    setBan(viec);
    setLoiHop("");
    try {
      await f();
    } catch (e) {
      khiLoi(String(e));
    }
    setBan("");
  };

  const q = { tab, loc, sap: sap?.k ?? "", giam: sap?.giam ?? false, trang, so_dong: soDong };
  const khoaMoi = JSON.stringify(q);
  /** Truy vấn đang dùng: theo sau `khoaMoi` khi người dùng ngừng gõ lọc. */
  const [khoa, setKhoa] = useState(khoaMoi);
  /** Truy vấn của kết quả đang hiện. */
  const [khoaXong, setKhoaXong] = useState("");
  const coLoc = Object.values(loc).some(dangLoc);
  /** Danh sách đang hiện chưa theo kịp lọc, sắp xếp, trang hoặc tab vừa chọn. */
  const dangTai = khoaXong !== khoaMoi;
  useEffect(() => {
    if (khoa === khoaMoi) return;
    // Chỉ đợi khi đổi bộ lọc; đổi trang, sắp xếp hay bỏ hết lọc thì tải ngay.
    const doiLoc = JSON.stringify(JSON.parse(khoa).loc) !== JSON.stringify(JSON.parse(khoaMoi).loc);
    const h = setTimeout(() => setKhoa(khoaMoi), doiLoc && coLoc ? CHO_GO : 0);
    return () => clearTimeout(h);
  }, [khoa, khoaMoi, coLoc]);
  const tai = useCallback(() => {
    // Chỉ nhận kết quả của lần gọi cuối; lần cũ bị backend dừng giữa chừng nên bỏ qua cả lỗi.
    const n = ++lanDoc;
    goi<TrangDanhSach>("danh_sach", { q: JSON.parse(khoa), lan: n })
      .then((r) => n === lanDoc && setKq(r), (e) => n === lanDoc && loi(e))
      .then(() => n === lanDoc && setKhoaXong(khoa));
    goi<typeof mailLoi>("mail_loi").then(setMailLoi, loi);
    goi<DanhMuc[]>("ds_danh_muc", { dem: false }).then(
      (ds) => setLoai(ds.find((d) => d.khoa === "loai_bao_lanh")?.gia_tri ?? []),
      loi,
    );
  }, [khoa]);
  useTuTai(tai);

  const nay = homNay();
  const daXoa = tab === "xoa";
  const hienCot = (c: Cot) => daXoa || !cotAn.has(c.k);
  const hienHang = (k: string) => daXoa || !cotAn.has(k);
  const cot = daXoa ? [COT_XOA, ...COT] : COT.filter(hienCot);
  const dong = kq?.dong ?? [];
  const tong = kq?.tong ?? 0;
  const soTab = { con: kq?.con ?? 0, het: kq?.het ?? 0, xoa: kq?.xoa ?? 0 };
  const tatCa = soTab.con + soTab.het;
  const boChon = () => setDanhDau(new Set());
  const datLai = () => {
    if (coLoc) boChon();
    setLoc({});
    setSap(null);
    setSoDong(SO_DONG);
    setTrang(1);
  };
  const doiCotAn = (an: Set<string>) => {
    setCotAn(an);
    localStorage.setItem(KHOA_COT_AN, JSON.stringify([...an]));
    // Ẩn cột thì bỏ luôn lọc và sắp xếp của nó, ẩn hàng Bộ lọc thì bỏ mọi lọc, để danh sách không bị lọc bởi ô không nhìn thấy.
    const boLoc = (k: string) => an.has(HANG_LOC) || an.has(k);
    const coLocAn = Object.entries(loc).some(([k, l]) => boLoc(k) && dangLoc(l));
    if (coLocAn) {
      setLoc(Object.fromEntries(Object.entries(loc).filter(([k]) => !boLoc(k))));
      boChon();
    }
    const boSap = sap && an.has(sap.k);
    if (boSap) setSap(null);
    if (coLocAn || boSap) setTrang(1);
  };
  const doiTab = (x: Tab) => {
    if (x === tab) return;
    setTab(x);
    setTrang(1);
    boChon();
    setKq((c) => c && { ...c, dong: [], tong: 0, tong_gia_tri: 0, tong_ky_quy: 0, trang: 1 });
  };
  const sapMacDinh: Sap = { k: daXoa ? "xoa_luc" : "het_han", giam: tab !== "con" };
  const sapNay = sap ?? sapMacDinh;
  const doiSap = (c: Cot) => {
    // Bấm lần lượt: tăng dần, giảm dần, rồi về mặc định.
    // Cột mặc định thì chỉ đổi qua lại hai chiều.
    const moi: Sap = { k: c.k, giam: sapNay.k === c.k && !sapNay.giam };
    const veMacDinh = sapNay.k === c.k && sapNay.giam && c.k !== sapMacDinh.k;
    setSap(veMacDinh || (moi.k === sapMacDinh.k && moi.giam === sapMacDinh.giam) ? null : moi);
    setTrang(1);
  };
  const soTrang = Math.max(1, Math.ceil(tong / soDong));
  const t = kq?.trang ?? 1;
  const dau = (t - 1) * soDong;
  const caTrang = dong.length > 0 && dong.every((b) => danhDau.has(b.id));
  const chon = (ds: BaoLanh[], co: boolean) =>
    setDanhDau((c) => {
      const s = new Set(c);
      for (const b of ds) co ? s.add(b.id) : s.delete(b.id);
      return s;
    });
  const tongCot: Record<string, number | undefined> = { gia_tri: kq?.tong_gia_tri, ky_quy: kq?.tong_ky_quy };

  const chonFile = async () => {
    const path = await open({ title: "Chọn file Excel", filters: [{ name: "Excel", extensions: ["xlsx", "xls", "xlsm"] }] }).catch(loi);
    if (path) lam("nhap", async () => setNhap(await goi<KetQuaDoc>("doc_excel", { path })));
  };
  const xacNhanNhap = () =>
    lam("nhap", async () => {
      const n = await goi<number>("nhap_excel", { ds: nhap!.moi, macdinh: macDinh });
      setNhap(null);
      p.bao(`Đã nhập ${hienSo(n)} thư bảo lãnh`);
    }, setLoiHop);
  const luuFile = async (phamvi: "tat_ca" | "con" | "het" | "chon") => {
    setXuat(false);
    const path = await save({
      title: "Lưu file Excel",
      defaultPath: `So theo doi thu bao lanh ${nay}.xlsx`,
      filters: [{ name: "Excel", extensions: ["xlsx"] }],
    }).catch(loi);
    if (path)
      lam("xuat", async () => {
        const n = await goi<number>("xuat_excel", { path, phamvi, ids: phamvi === "chon" ? [...danhDau] : [] });
        p.bao(`Đã xuất ${hienSo(n)} dòng ra ${path}`, false, path);
      });
  };
  const hoiXoa = (ids: number[]) => {
    goi<BaoLanh[]>("theo_ids", { ids: ids.slice(0, 20), daxoa: daXoa }).then((mau) => setXoa({ ids, mau }), loi);
  };
  /** Lưu bản sao ngay rồi mở ra để sửa. */
  const taoBanSao = () =>
    lam("sao", async () => {
      const id = await goi<number>("luu_bao_lanh", { b: { ...saoTu!, id: 0 } });
      const [b] = await goi<BaoLanh[]>("theo_ids", { ids: [id], daxoa: false });
      setSaoTu(null);
      setSua(b);
    }, setLoiHop);
  const khoiPhuc = (ids: number[]) =>
    lam("khoi_phuc", async () => {
      const n = await goi<number>("khoi_phuc", { ids });
      boChon();
      p.bao(`Đã khôi phục ${hienSo(n)} thư bảo lãnh`);
    });

  const o = (c: Cot, b: BaoLanh) => {
    const v = c.lay(b);
    if (c.k === "xoa_luc") return `${hienNgay(v as string, k)} ${b.xoa_luc!.slice(11)}`;
    if (c.kieu === "ngay") return hienNgay(v as string | null, k);
    if (c.k === "ty_le") return hienTyLe(v as number);
    if (c.kieu === "so") return hienSo(v as number);
    if (c.kieu === "co") return v ? <DauTich /> : "";
    // Ghi chú dài chỉ hiện 2 dòng, rê chuột để xem đủ.
    if (c.k === "ghi_chu") return v && <div className="hai-dong" title={v as string}>{v}</div>;
    return v;
  };
  const chuThich = (c: Cot, b: BaoLanh) => {
    if (c.k === "xoa_luc") {
      const n = NGAY_GIU - cachNgay(b.xoa_luc!.slice(0, 10), nay);
      return n > 0 ? `Tự xóa hẳn sau ${n} ngày` : "Tự xóa hẳn hôm nay";
    }
    return c.k === "het_han" && !daXoa ? canhBaoHan(b.ngay_het_han) : "";
  };
  const tieuDe = (c: Cot, rowSpan?: number) => {
    const dang = sapNay.k === c.k;
    return (
      <th key={c.k} rowSpan={rowSpan} aria-sort={dang ? (sapNay.giam ? "descending" : "ascending") : undefined}>
        <button className={dang ? "sap dang-sap" : "sap"} title={`Sắp xếp theo ${c.ten}`} onClick={() => doiSap(c)}>
          {c.ten}
          <svg width="9" height="14" viewBox="0 0 9 14" aria-hidden>
            <path className={dang && !sapNay.giam ? "bat" : ""} d="M4.5 1L8 5.5H1z" />
            <path className={dang && sapNay.giam ? "bat" : ""} d="M4.5 13L1 8.5h7z" />
          </svg>
        </button>
      </th>
    );
  };

  return (
    <main className={daXoa ? "ds da-xoa" : "ds"}>
      {!thieuEmail(p.cauHinh) && !daXoa && mailLoi.so_luong > 0 && (
        <div className="bang-tin do" role="alert">
          <span>Chưa gửi được email nhắc cho {hienSo(mailLoi.so_luong)} thư bảo lãnh, ứng dụng sẽ tự gửi lại. {mailLoi.ly_do}</span>
          <button onClick={() => goi("gui_lai_mail").catch(loi)}>Gửi lại ngay</button>
        </div>
      )}

      <div className="thanh">
        {daXoa ? (
          <h2>Thư bảo lãnh đã xóa <span>{hienSo(soTab.xoa)}</span></h2>
        ) : (
          <div className="tab" role="tablist">
            {(["con", "het"] as const).map((x) => (
              <button key={x} role="tab" aria-selected={tab === x} onClick={() => doiTab(x)}>
                {TEN_TAB[x]} <span>{hienSo(soTab[x])}</span>
              </button>
            ))}
          </div>
        )}
        {!daXoa && <ChonCot an={cotAn} onDoi={doiCotAn} />}
        {(coLoc || sap || soDong !== SO_DONG || t > 1) && (
          <button title={`Bỏ mọi bộ lọc và sắp xếp, về trang 1 và ${SO_DONG} dòng mỗi trang`} onClick={datLai}>Đặt lại bộ lọc</button>
        )}
        {kq && dangTai && <span className="dang-tai" role="status"><span className="xoay" aria-hidden />Đang tải danh sách…</span>}
        <span className="gian" />
        {daXoa ? (
          <>
            <Nut dang={ban === "khoi_phuc"} disabled={!danhDau.size || !!ban} onClick={() => khoiPhuc([...danhDau])}>
              Khôi phục đã chọn{danhDau.size > 0 && ` (${hienSo(danhDau.size)})`}
            </Nut>
            <Nut className="do" disabled={!danhDau.size || !!ban} onClick={() => hoiXoa([...danhDau])}>
              Xóa vĩnh viễn{danhDau.size > 0 && ` (${hienSo(danhDau.size)})`}
            </Nut>
          </>
        ) : (
          <>
            <Nut className="do" disabled={!danhDau.size || !!ban} onClick={() => hoiXoa([...danhDau])}>
              Xóa đã chọn{danhDau.size > 0 && ` (${hienSo(danhDau.size)})`}
            </Nut>
            <Nut dang={ban === "nhap"} disabled={!!ban} onClick={chonFile}>{ban === "nhap" ? "Đang nhập…" : "Nhập Excel"}</Nut>
            <Nut dang={ban === "xuat"} disabled={!!ban || !tatCa} onClick={() => setXuat(true)}>{ban === "xuat" ? "Đang xuất…" : "Xuất Excel"}</Nut>
            <button className="chinh" onClick={() => setSua(banGhiMoi())}>Thêm thư bảo lãnh</button>
          </>
        )}
      </div>

      {daXoa && (
        <p className="ghi-chu-xoa">
          Các thư đã xóa không còn được nhắc hạn. Mỗi thư được giữ {NGAY_GIU} ngày để khôi phục, sau đó tự xóa vĩnh viễn.
        </p>
      )}

      {danhDau.size > 0 && (
        <div className="hang">
          <span>Đang chọn {hienSo(danhDau.size)} hàng.</span>
          {caTrang && !dangTai && danhDau.size < tong && (
            <button className="nhe" onClick={() => goi<number[]>("loc_ids", { q }).then((ids) => setDanhDau(new Set(ids)), loi)}>
              Chọn tất cả {hienSo(tong)} hàng{coLoc ? " khớp bộ lọc" : daXoa ? "" : " trong tab"}
            </button>
          )}
          <button className="nhe" onClick={boChon}>Bỏ chọn</button>
        </div>
      )}

      <div className="cuon">
        <table style={{ width: 40 + 50 + COT_NUT + cot.reduce((s, c) => s + c.rong, 0) }}>
          <colgroup>
            <col style={{ width: 40 }} />
            <col style={{ width: 50 }} />
            {cot.map((c) => <col key={c.k} style={{ width: c.rong }} />)}
            <col style={{ width: COT_NUT }} />
          </colgroup>
          <thead>
            <tr>
              <th rowSpan={2}>
                <input
                  type="checkbox"
                  aria-label="Chọn tất cả hàng trong trang"
                  checked={caTrang}
                  ref={(e) => { if (e) e.indeterminate = !caTrang && dong.some((b) => danhDau.has(b.id)); }}
                  onChange={(e) => chon(dong, e.target.checked)}
                />
              </th>
              <th rowSpan={2}>STT</th>
              {daXoa && tieuDe(COT_XOA, 2)}
              {NHOM.map(([ten, ds]) => {
                const n = ds.filter(hienCot).length;
                return n > 0 && <th key={ten} colSpan={n}>{ten}</th>;
              })}
              {COT.slice(-1).filter(hienCot).map((c) => tieuDe(c, 2))}
              <th rowSpan={2} className="dinh">Thao tác</th>
            </tr>
            <tr>{NHOM.flatMap(([, ds]) => ds).filter(hienCot).map((c) => tieuDe(c))}</tr>
            {hienHang(HANG_LOC) && <tr className="loc">
              <th />
              <th />
              {cot.map((c) => (
                <th key={c.k}>
                  <OLoc c={c} chon={loai} l={loc[c.k] ?? {}} onDoi={(l) => { setLoc((x) => ({ ...x, [c.k]: l })); setTrang(1); boChon(); }} />
                </th>
              ))}
              <th className="dinh" />
            </tr>}
          </thead>
          <tbody>
            {dong.map((b, i) => (
              <tr key={b.id} className={danhDau.has(b.id) ? "da-chon" : ""} onDoubleClick={() => setSua(b)}>
                <td onDoubleClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" aria-label={`Chọn hàng ${dau + i + 1}`} checked={danhDau.has(b.id)} onChange={(e) => chon([b], e.target.checked)} />
                </td>
                <td>{dau + i + 1}</td>
                {cot.map((c) => {
                  const ct = chuThich(c, b);
                  return (
                    <td key={c.k} className={c.k === "ghi_chu" ? "trai" : c.k === "gia_tri" || c.k === "ky_quy" ? "phai" : ""}>
                      {o(c, b)}
                      {ct && <em>{ct}</em>}
                    </td>
                  );
                })}
                <td className="dinh" onDoubleClick={(e) => e.stopPropagation()}>
                  {daXoa ? (
                    <>
                      <NutIcon icon="xem" ten="Xem chi tiết" onClick={() => setSua(b)} />
                      <NutIcon icon="khoi_phuc" ten="Khôi phục" disabled={!!ban} onClick={() => khoiPhuc([b.id])} />
                      <NutIcon icon="xoa" ten="Xóa vĩnh viễn" className="do" disabled={!!ban} onClick={() => setXoa({ ids: [b.id], mau: [b] })} />
                    </>
                  ) : (
                    <>
                      <NutIcon icon="sua" ten="Sửa" onClick={() => setSua(b)} />
                      <NutIcon icon="sao" ten="Tạo bản sao" disabled={!!ban} onClick={() => { setLoiHop(""); setSaoTu(b); }} />
                      <NutIcon icon="xoa" ten="Xóa" className="do" disabled={!!ban} onClick={() => setXoa({ ids: [b.id], mau: [b] })} />
                    </>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
          {hienHang(HANG_TONG) && tong > 0 && cot.some((c) => c.k in tongCot) && (
            <tfoot title={coLoc ? "Tính trên mọi thư khớp bộ lọc, gồm cả các trang khác" : "Tính trên mọi thư của danh sách này, gồm cả các trang khác"}>
              <tr>
                <td colSpan={2}>Tổng</td>
                {cot.map((c) => <td key={c.k} className="phai">{c.k in tongCot && hienSo(tongCot[c.k] ?? 0)}</td>)}
                <td className="dinh" />
              </tr>
            </tfoot>
          )}
        </table>
        {!kq && <p className="trong">Đang tải…</p>}
        {kq && !tong && !dangTai && (coLoc || !soTab[tab]) && (
          <p className="trong">
            {coLoc ? "Không có thư bảo lãnh nào khớp bộ lọc."
              : daXoa ? "Chưa có thư bảo lãnh nào bị xóa."
              : tab === "het" ? "Chưa có thư bảo lãnh nào hết hạn."
              : "Chưa có thư bảo lãnh nào còn hạn. Thêm mới hoặc nhập từ file Excel đang dùng."}
          </p>
        )}
      </div>

      <div className="phan-trang">
        <span>{tong ? `${hienSo(dau + 1)}–${hienSo(Math.min(dau + soDong, tong))} trong ${hienSo(tong)} dòng` : "0 dòng"}</span>
        <span className="gian" />
        <label>
          Số dòng mỗi trang{" "}
          <select value={soDong} onChange={(e) => { setSoDong(+e.target.value); setTrang(1); }}>
            {[10, 20, 50, 100, 200].map((n) => <option key={n}>{n}</option>)}
          </select>
        </label>
        <button disabled={t <= 1} onClick={() => setTrang(t - 1)}>Trước</button>
        <span>Trang {hienSo(t)} / {hienSo(soTrang)}</span>
        <button disabled={t >= soTrang} onClick={() => setTrang(t + 1)}>Sau</button>
      </div>

      {sua && <FormBaoLanh banDau={sua} emailMacDinh={p.cauHinh?.email_nhan ?? []} bao={p.bao} onDong={() => setSua(null)} onXoa={() => chon([sua], false)} />}

      {saoTu && (
        <HopThoai
          tieuDe="Tạo bản sao thư bảo lãnh?"
          giuKhiEsc={!!ban}
          onDong={() => setSaoTu(null)}
          loi={loiHop}
          nut={
            <>
              <button disabled={!!ban} onClick={() => setSaoTu(null)}>Hủy</button>
              <Nut autoFocus className="chinh" dang={ban === "sao"} onClick={taoBanSao}>{ban === "sao" ? "Đang tạo…" : "Tạo bản sao"}</Nut>
            </>
          }
        >
          <p><b>{tenNgan(saoTu)}</b></p>
          <p>Bản sao có đủ nội dung và lịch nhắc của thư này, được thêm ngay vào danh sách rồi mở ra để bạn sửa.</p>
        </HopThoai>
      )}

      {xoa && (
        <HopXoa
          ids={xoa.ids}
          mau={xoa.mau}
          vinhVien={daXoa}
          bao={p.bao}
          onDong={() => setXoa(null)}
          onXong={() => { boChon(); setXoa(null); }}
        />
      )}

      {xuat && (
        <HopThoai tieuDe="Xuất Excel" onDong={() => setXuat(false)} nut={<button onClick={() => setXuat(false)}>Hủy</button>}>
          <div className="lua-chon">
            <button onClick={() => luuFile("tat_ca")}>Tất cả, gồm còn hạn và hết hạn<span>{hienSo(tatCa)} dòng</span></button>
            <button disabled={!soTab[tab]} onClick={() => luuFile(tab as "con" | "het")}>
              Tất cả của tab {TEN_TAB[tab]}<span>{hienSo(soTab[tab])} dòng</span>
            </button>
            <button disabled={!danhDau.size} onClick={() => luuFile("chon")}>Các hàng đang chọn<span>{hienSo(danhDau.size)} dòng</span></button>
          </div>
          <small>File không gồm email nhận thêm.</small>
        </HopThoai>
      )}

      {nhap && (
        <HopThoai
          tieuDe="Nhập từ Excel"
          rong={560}
          giuKhiEsc={!!ban}
          onDong={() => setNhap(null)}
          loi={loiHop}
          nut={
            <>
              <button disabled={!!ban} onClick={() => setNhap(null)}>Hủy</button>
              <Nut className="chinh" dang={ban === "nhap"} disabled={!nhap.moi.length} onClick={xacNhanNhap}>
                {ban === "nhap" ? "Đang nhập…" : `Nhập ${hienSo(nhap.moi.length)} dòng`}
              </Nut>
            </>
          }
        >
          <p>Đọc được <b>{hienSo(nhap.moi.length)}</b> thư bảo lãnh mới.</p>
          <label className="chon">
            <input type="checkbox" checked={macDinh} disabled={!!ban} onChange={(e) => setMacDinh(e.target.checked)} />
            Đặt mặc định 3 lần nhắc cho các dòng này
          </label>
          {nhap.gia_tri_moi.length > 0 && (
            <>
              <p>{hienSo(nhap.gia_tri_moi.length)} giá trị chưa có, sẽ được thêm vào trang Danh mục:</p>
              <DongFile ds={nhap.gia_tri_moi} />
            </>
          )}
          {nhap.loi.length > 0 && (
            <>
              <p className="loi">{hienSo(nhap.loi.length)} dòng lỗi, sẽ không được nhập:</p>
              <DongFile ds={nhap.loi} />
            </>
          )}
          {nhap.trung.length > 0 && (
            <>
              <p>{hienSo(nhap.trung.length)} dòng đã có trong sổ (trùng số thư bảo lãnh), sẽ bỏ qua:</p>
              <DongFile ds={nhap.trung} />
            </>
          )}
        </HopThoai>
      )}
    </main>
  );
}

/** Chỉ hiện 200 dòng đầu để file rất lớn không làm treo giao diện. */
const DongFile = ({ ds }: { ds: string[] }) => (
  <ul className="ket-qua">
    {ds.slice(0, 200).map((s) => <li key={s}>{s}</li>)}
    {ds.length > 200 && <li>và {hienSo(ds.length - 200)} dòng khác</li>}
  </ul>
);
