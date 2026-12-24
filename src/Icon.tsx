import type { ButtonHTMLAttributes } from "react";

/** Icon vẽ trong khung 16x16, chỉ dùng nét. */
const NET = {
  sua: "M11 2.5l2.5 2.5L5.5 13 2.5 13.5 3 10.5zM9.5 4L12 6.5",
  sao: "M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3",
  xoa: "M2.5 4.5h11M6 4.5V3h4v1.5M4 4.5l.6 9h6.8l.6-9M6.7 7v4M9.3 7v4",
  xem: "M1.5 8C3 5 5.3 3.5 8 3.5S13 5 14.5 8C13 11 10.7 12.5 8 12.5S3 11 1.5 8zM10 8a2 2 0 1 1-4 0a2 2 0 1 1 4 0z",
  khoi_phuc: "M2.5 3v3.5H6M2.8 6.5a5.5 5.5 0 1 1-.3 2.5",
};
export type TenIcon = keyof typeof NET;

export const Icon = ({ ten }: { ten: TenIcon }) => (
  <svg className="icon" width="16" height="16" viewBox="0 0 16 16" aria-hidden><path d={NET[ten]} /></svg>
);

/** Nút chỉ có icon; tên hiện khi rê chuột. `nhan` là tên đầy đủ cho trình đọc màn hình nếu cần khác. */
export const NutIcon = ({ icon, ten, nhan, className = "", ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { icon: TenIcon; ten: string; nhan?: string }) => (
  <button type="button" {...p} className={`nhe nut-icon ${className}`} title={ten} aria-label={nhan ?? ten}><Icon ten={icon} /></button>
);
