import { useState } from "react";
import { type Guarantee, call, formatNumber } from "./api";
import { Modal, Button } from "./common";

/** Keep in sync with RETENTION_DAYS in db/guarantee.rs. */
export const RETENTION_DAYS = 30;

export const shortName = (b: Guarantee) => [b.customer, b.project, b.guarantee_no || b.contract_no].filter(Boolean).join(" - ");

/** Asks, then deletes guarantees; shared by the list and the form. `samples`: the first few, to show their names. */
export function DeleteDialog(p: { ids: number[]; samples: Guarantee[]; permanent?: boolean; notify: (s: string) => void; onClose: () => void; onDone: () => void }) {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const many = p.ids.length > 1;
  const remove = async () => {
    setLoading(true);
    setError("");
    try {
      const n = await call<number>(p.permanent ? "purge" : "delete_guarantees", { ids: p.ids });
      p.notify(`Đã xóa ${p.permanent ? "vĩnh viễn " : ""}${formatNumber(n)} thư bảo lãnh`);
      p.onDone();
    } catch (e) {
      setError(String(e));
      setLoading(false);
    }
  };
  return (
    <Modal
      danger
      title={`Xóa ${p.permanent ? "vĩnh viễn " : ""}${many ? `${formatNumber(p.ids.length)} ` : ""}thư bảo lãnh?`}
      keepOnEscape={loading}
      onClose={p.onClose}
      error={error}
      actions={
        <>
          <button autoFocus disabled={loading} onClick={p.onClose}>Hủy</button>
          <Button className="danger" loading={loading} onClick={remove}>{loading ? "Đang xóa…" : p.permanent ? "Xóa vĩnh viễn" : "Xóa"}</Button>
        </>
      }
    >
      <ul className={many ? "result-list" : ""}>
        {p.samples.map((b) => <li key={b.id}><b>{shortName(b)}</b></li>)}
        {p.ids.length > p.samples.length && <li>và {formatNumber(p.ids.length - p.samples.length)} thư khác</li>}
      </ul>
      <p>
        {p.permanent
          ? "Không thể khôi phục sau khi xóa vĩnh viễn."
          : `Sẽ ngừng nhắc hạn. Có thể khôi phục từ mục Đã xóa trong ${RETENTION_DAYS} ngày.`}
      </p>
    </Modal>
  );
}
