import { type FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { type DanhMuc, type GiaTri, goi, hienSo, useTuTai } from "./api";
import { HopThoai, Nut } from "./chung";
import { NutIcon } from "./Icon";

const KIEU = [
  { nhieu: false, ten: "Chọn một", mo: "Mỗi thư bảo lãnh chỉ có một giá trị" },
  { nhieu: true, ten: "Chọn nhiều", mo: "Mỗi thư bảo lãnh có thể có nhiều giá trị" },
];

/** Quản lý các giá trị cho phép chọn trong form. Mọi thay đổi được lưu ngay. */
export function TrangDanhMuc(p: { bao: (s: string, loi?: boolean) => void }) {
  const [ds, setDs] = useState<DanhMuc[] | null>(null);
  const [khoa, setKhoa] = useState("");
  const tai = useCallback(() => {
    goi<DanhMuc[]>("ds_danh_muc", { dem: true }).then(setDs, (e) => p.bao(String(e), true));
  }, [p.bao]);
  useTuTai(tai);
  const d = ds?.find((x) => x.khoa === khoa) ?? ds?.[0];

  return (
    <main className="danh-muc">
      <nav aria-label="Danh mục">
        <h2>Danh mục</h2>
        {ds?.map((x) => (
          <button key={x.khoa} aria-current={x === d ? "true" : undefined} onClick={() => setKhoa(x.khoa)}>
            {x.ten} <span>{x.gia_tri.length}</span>
          </button>
        ))}
      </nav>
      {d ? <ChiTiet key={d.khoa} d={d} bao={p.bao} /> : <p className="trong">Đang tải…</p>}
    </main>
  );
}

function ChiTiet({ d, bao }: { d: DanhMuc; bao: (s: string, loi?: boolean) => void }) {
  const [moi, setMoi] = useState("");
  const [loiThem, setLoiThem] = useState("");
  const [loiKieu, setLoiKieu] = useState("");
  const [ban, setBan] = useState(false);
  const [sua, setSua] = useState<{ id: number; ten: string; loi: string } | null>(null);
  const [xoa, setXoa] = useState<{ g: GiaTri; loi: string } | null>(null);
  const oMoi = useRef<HTMLInputElement>(null);
  const oSua = useRef<HTMLInputElement>(null);
  useEffect(() => oSua.current?.select(), [sua?.id]);

  const lam = async (f: () => Promise<void>, khiLoi: (e: string) => void) => {
    setBan(true);
    try {
      await f();
    } catch (e) {
      khiLoi(String(e));
    }
    setBan(false);
  };
  const them = (e: FormEvent) => {
    e.preventDefault();
    lam(async () => {
      await goi("them_gia_tri", { khoa: d.khoa, ten: moi });
      setMoi("");
      setLoiThem("");
    }, setLoiThem).then(() => oMoi.current?.focus());
  };
  const doiKieu = (nhieu: boolean) =>
    lam(async () => {
      await goi("dat_kieu_danh_muc", { khoa: d.khoa, nhieu });
      setLoiKieu("");
    }, setLoiKieu);
  const luuTen = (g: GiaTri) => {
    if (sua!.ten.trim() === g.ten) return setSua(null);
    lam(async () => {
      await goi("doi_ten_gia_tri", { id: g.id, ten: sua!.ten });
      setSua(null);
      bao("Đã đổi tên");
    }, (loi) => setSua((s) => s && { ...s, loi }));
  };
  const xacNhanXoa = () =>
    lam(async () => {
      await goi("xoa_gia_tri", { id: xoa!.g.id });
      setXoa(null);
      bao(`Đã xóa "${xoa!.g.ten}" khỏi danh mục ${d.ten}`);
    }, (loi) => setXoa((x) => x && { ...x, loi }));

  const dung = (g: GiaTri) => {
    const s = [g.dang_dung && `${hienSo(g.dang_dung)} thư`, g.da_xoa && `${hienSo(g.da_xoa)} thư đã xóa`].filter(Boolean);
    return s.length ? s.join(", ") : "Chưa dùng";
  };

  return (
    <section>
      <h2>{d.ten}</h2>

      <fieldset className="kieu" disabled={ban}>
        <legend>Cách chọn trong form</legend>
        {KIEU.map((k) => (
          <label key={k.ten} className={d.nhieu === k.nhieu ? "dang-chon" : ""}>
            <input type="radio" name={`kieu-${d.khoa}`} checked={d.nhieu === k.nhieu} onChange={() => doiKieu(k.nhieu)} />
            <span>
              <b>{k.ten}</b>
              <small>{k.mo}</small>
            </span>
          </label>
        ))}
        {loiKieu && <small className="loi" role="alert">{loiKieu}</small>}
      </fieldset>

      <form className={loiThem ? "them sai" : "them"} onSubmit={them}>
        <label htmlFor="gia-tri-moi">Thêm giá trị</label>
        <div>
          <input
            id="gia-tri-moi"
            ref={oMoi}
            value={moi}
            placeholder="Nhập tên rồi nhấn Enter"
            onChange={(e) => {
              setMoi(e.target.value);
              setLoiThem("");
            }}
          />
          <button className="chinh" disabled={ban || !moi.trim()}>Thêm</button>
        </div>
        {loiThem && <small className="loi" role="alert">{loiThem}</small>}
      </form>

      {d.gia_tri.length === 0 && <p className="trong">Chưa có giá trị nào. Thêm giá trị đầu tiên ở ô phía trên.</p>}
      <ul className="gia-tri">
        {d.gia_tri.map((g) =>
          sua?.id === g.id ? (
            <li key={g.id} className={sua.loi ? "sai" : ""}>
              <form onSubmit={(e) => { e.preventDefault(); luuTen(g); }} onKeyDown={(e) => e.key === "Escape" && setSua(null)}>
                <input
                  ref={oSua}
                  autoFocus
                  aria-label={`Tên mới của ${g.ten}`}
                  value={sua.ten}
                  onChange={(e) => setSua({ ...sua, ten: e.target.value, loi: "" })}
                />
                <button className="chinh" disabled={ban || !sua.ten.trim()}>Lưu</button>
                <button type="button" onClick={() => setSua(null)}>Hủy</button>
              </form>
              {sua.loi ? <small className="loi" role="alert">{sua.loi}</small>
                : g.dang_dung + g.da_xoa > 0 && <small>Tên mới sẽ hiện trong {dung(g)}.</small>}
            </li>
          ) : (
            <li key={g.id}>
              <span>{g.ten}</span>
              <small>{dung(g)}</small>
              <NutIcon icon="sua" ten="Sửa" nhan={`Sửa ${g.ten}`} onClick={() => setSua({ id: g.id, ten: g.ten, loi: "" })} />
              <NutIcon icon="xoa" ten="Xóa" nhan={`Xóa ${g.ten}`} className="do" onClick={() => setXoa({ g, loi: "" })} />
            </li>
          ),
        )}
      </ul>

      {xoa && (
        <HopThoai
          nguy
          tieuDe="Xóa giá trị?"
          giuKhiEsc={ban}
          onDong={() => setXoa(null)}
          loi={xoa.loi}
          nut={
            xoa.loi ? (
              <button autoFocus onClick={() => setXoa(null)}>Đóng</button>
            ) : (
              <>
                <button autoFocus disabled={ban} onClick={() => setXoa(null)}>Hủy</button>
                <Nut className="nguy" dang={ban} onClick={xacNhanXoa}>{ban ? "Đang kiểm tra…" : "Xóa"}</Nut>
              </>
            )
          }
        >
          <p>Xóa <b>{xoa.g.ten}</b> khỏi danh mục {d.ten}? Sau khi xóa, form sẽ không còn giá trị này để chọn.</p>
          {!xoa.loi && <small>Chỉ xóa được khi không có thư bảo lãnh nào đang dùng, kể cả thư ở trang Đã xóa.</small>}
        </HopThoai>
      )}
    </section>
  );
}
