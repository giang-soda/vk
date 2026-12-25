import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createContext, useContext, useEffect } from "react";

export interface Nhac {
  id: number;
  thoi_diem: string; // YYYY-MM-DDTHH:MM
  mail_tt: string;
  mail_loi: string | null;
  dialog_tt: string;
}

export interface BaoLanh {
  id: number;
  so_hd: string;
  khach_hang: string;
  du_an: string;
  /** Các giá trị đã chọn theo khóa của danh mục, ví dụ "loai_bao_lanh". */
  danh_muc: Record<string, DaChon[]>;
  ngan_hang: string;
  so_thu: string;
  ngay_phat_hanh: string | null; // YYYY-MM-DD
  gia_tri: number;
  ty_le_ky_quy: number; // phần trăm
  ngay_het_han: string;
  can_gia_han: boolean;
  ngay_nhac_gia_han: string | null; // tính từ lịch nhắc
  ghi_chu: string;
  emails: string[];
  nhac: Nhac[];
  xoa_luc: string | null;
}

export interface DaChon { id: number; ten: string }

/** Tên các giá trị đã chọn trong một danh mục, nối bằng "; ". */
export const tenDaChon = (b: BaoLanh, khoa: string) => (b.danh_muc[khoa] ?? []).map((x) => x.ten).join("; ");

export interface GiaTri {
  id: number;
  ten: string;
  dang_dung: number;
  da_xoa: number;
}

export interface DanhMuc {
  khoa: string;
  ten: string;
  nhieu: boolean;
  gia_tri: GiaTri[];
}

export interface TrangDanhSach {
  dong: BaoLanh[];
  trang: number;
  tong: number;
  tong_gia_tri: number;
  tong_ky_quy: number;
  con: number;
  het: number;
  xoa: number;
}

export interface NhacDenHan {
  id: number;
  con_ngay: number;
  bao_lanh: BaoLanh;
}

export interface CauHinh {
  smtp_host: string;
  smtp_port: number;
  email_gui: string;
  ten_gui: string;
  email_nhan: string[];
  dinh_dang_ngay: DinhDang;
  tu_khoi_dong: boolean;
  tu_mo_lai: boolean;
  co_mat_khau: boolean;
}

export const goi = <T,>(lenh: string, args?: Record<string, unknown>) => invoke<T>(lenh, args);

/** Gọi `tai` ngay và mỗi khi dữ liệu thay đổi hoặc cửa sổ được mở lại. */
export function useTuTai(tai: () => void) {
  useEffect(() => {
    tai();
    const bo = listen("du-lieu-doi", tai);
    window.addEventListener("focus", tai);
    return () => {
      bo.then((f) => f());
      window.removeEventListener("focus", tai);
    };
  }, [tai]);
}

// ---------- Ngày ----------

export type DinhDang = "dmy" | "mdy" | "ymd";
export const MAU_NGAY: Record<DinhDang, string> = { dmy: "ngày/tháng/năm", mdy: "tháng/ngày/năm", ymd: "năm-tháng-ngày" };
export const DinhDangContext = createContext<DinhDang>("dmy");
export const useDinhDang = () => useContext(DinhDangContext);

const hai = (n: number) => String(n).padStart(2, "0");
export const isoNgay = (d: Date) => `${d.getFullYear()}-${hai(d.getMonth() + 1)}-${hai(d.getDate())}`;
export const isoGio = (d: Date) => `${isoNgay(d)}T${hai(d.getHours())}:${hai(d.getMinutes())}`;
export const homNay = () => isoNgay(new Date());

export function congNgay(iso: string, n: number) {
  const [y, m, d] = iso.split("-").map(Number);
  return isoNgay(new Date(y, m - 1, d + n));
}

export function hienNgay(iso: string | null, k: DinhDang) {
  if (!iso) return "";
  const [y, m, d] = iso.split("-");
  if (k === "ymd") return iso;
  return k === "mdy" ? `${+m}/${+d}/${y}` : `${d}/${m}/${y}`;
}

export function ngayChu(iso: string) {
  const [y, m, d] = iso.split("-").map(Number);
  return `ngày ${d} tháng ${m} năm ${y}`;
}

/** null nếu chuỗi không phải ngày hợp lệ. */
export function docNgay(s: string, k: DinhDang): string | null {
  const p = s.trim().match(k === "ymd" ? /^(\d{4})[/\-.](\d{1,2})[/\-.](\d{1,2})$/ : /^(\d{1,2})[/\-.](\d{1,2})[/\-.](\d{4})$/);
  if (!p) return null;
  const [a, b, c] = [+p[1], +p[2], +p[3]];
  const [y, m, d] = k === "ymd" ? [a, b, c] : k === "mdy" ? [c, a, b] : [c, b, a];
  const t = new Date(y, m - 1, d);
  return y >= 1990 && y < 2200 && t.getMonth() === m - 1 && t.getDate() === d ? isoNgay(t) : null;
}

export const nhacMoi = (thoi_diem: string): Nhac => ({
  id: 0, thoi_diem, mail_tt: "", mail_loi: null, dialog_tt: "",
});
const lichTruoc = (hetHan: string, soNgay: number[]) => soNgay.map((n) => nhacMoi(`${congNgay(hetHan, -n)}T09:00`));
/** Khớp với `lich_mac_dinh` trong db.rs. */
const NGAY_NHAC = [12, 11, 10];
export const cachNgay = (tu: string, den: string) => Math.round((Date.parse(den) - Date.parse(tu)) / 864e5);
/** Chữ báo sắp hết hạn trong danh sách và form, bắt đầu cùng lần nhắc mặc định đầu tiên. */
export function canhBaoHan(hetHan: string) {
  const n = cachNgay(homNay(), hetHan);
  return n >= 0 && n <= Math.max(...NGAY_NHAC) ? (n ? `Còn ${n} ngày` : "Hôm nay") : "";
}
export const lichMacDinh = (hetHan: string) => lichTruoc(hetHan, NGAY_NHAC);
/** Mặc định của bản cũ, thư đã lưu trước đây còn dùng. */
const lichMacDinhCu = (hetHan: string) => lichTruoc(hetHan, [3, 1, 0]);

/** Lịch đang đúng một kiểu mặc định của hạn cũ thì trả về lịch cùng kiểu cho hạn mới, không thì null. */
export function doiLichTheoHan(lich: Nhac[], hanCu: string, hanMoi: string) {
  const khoa = (ds: Nhac[]) => ds.map((n) => n.thoi_diem).sort().join();
  const kieu = [lichMacDinh, lichMacDinhCu].find((f) => khoa(f(hanCu)) === khoa(lich));
  return kieu ? kieu(hanMoi) : null;
}

export const conBaoNhieu = (n: number) =>
  n === 0 ? "Hết hạn hôm nay" : n > 0 ? `Còn ${n} ngày là hết hạn` : `Đã quá hạn ${-n} ngày`;

// ---------- Số ----------

/** Thiếu thông tin nào trong số này thì chưa gửi được email nhắc. */
export const thieuEmail = (h: CauHinh | null) => !!h && (!h.email_gui || !h.co_mat_khau || !h.email_nhan.length);

export const hienSo = (n: number) => n.toLocaleString("en-US");
export const hienTyLe = (n: number) =>
  `${n.toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 3 })}%`;
export const kyQuy = (b: Pick<BaoLanh, "gia_tri" | "ty_le_ky_quy">) =>
  Math.round((b.gia_tri * b.ty_le_ky_quy) / 100);

export const laEmail = (s: string) => /^[a-z0-9_%+-]+(\.[a-z0-9_%+-]+)*@[a-z0-9-]+(\.[a-z0-9-]+)+$/i.test(s);
