import { useState } from "react";
import { type BaoLanh, goi, hienSo } from "./api";
import { HopThoai, Nut } from "./chung";

/** Khớp với NGAY_GIU trong db.rs. */
export const NGAY_GIU = 30;

export const tenNgan = (b: BaoLanh) => [b.khach_hang, b.du_an, b.so_thu || b.so_hd].filter(Boolean).join(" - ");

/** Hỏi rồi xóa thư bảo lãnh, dùng chung cho danh sách và form. `mau`: vài thư đầu để hiện tên. */
export function HopXoa(p: { ids: number[]; mau: BaoLanh[]; vinhVien?: boolean; bao: (s: string) => void; onDong: () => void; onXong: () => void }) {
  const [dang, setDang] = useState(false);
  const [loi, setLoi] = useState("");
  const nhieu = p.ids.length > 1;
  const xoa = async () => {
    setDang(true);
    setLoi("");
    try {
      const n = await goi<number>(p.vinhVien ? "xoa_vinh_vien" : "xoa_bao_lanh", { ids: p.ids });
      p.bao(`Đã xóa ${p.vinhVien ? "vĩnh viễn " : ""}${hienSo(n)} thư bảo lãnh`);
      p.onXong();
    } catch (e) {
      setLoi(String(e));
      setDang(false);
    }
  };
  return (
    <HopThoai
      nguy
      tieuDe={`Xóa ${p.vinhVien ? "vĩnh viễn " : ""}${nhieu ? `${hienSo(p.ids.length)} ` : ""}thư bảo lãnh?`}
      giuKhiEsc={dang}
      onDong={p.onDong}
      loi={loi}
      nut={
        <>
          <button autoFocus disabled={dang} onClick={p.onDong}>Hủy</button>
          <Nut className="nguy" dang={dang} onClick={xoa}>{dang ? "Đang xóa…" : p.vinhVien ? "Xóa vĩnh viễn" : "Xóa"}</Nut>
        </>
      }
    >
      <ul className={nhieu ? "ket-qua" : ""}>
        {p.mau.map((b) => <li key={b.id}><b>{tenNgan(b)}</b></li>)}
        {p.ids.length > p.mau.length && <li>và {hienSo(p.ids.length - p.mau.length)} thư khác</li>}
      </ul>
      <p>
        {p.vinhVien
          ? "Không thể khôi phục sau khi xóa vĩnh viễn."
          : `Sẽ ngừng nhắc hạn. Có thể khôi phục từ mục Đã xóa trong ${NGAY_GIU} ngày.`}
      </p>
    </HopThoai>
  );
}
