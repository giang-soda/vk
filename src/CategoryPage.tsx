import { type FormEvent, useCallback, useEffect, useRef, useState } from "react";
import { type Category, type CategoryValue, call, formatNumber, useAutoReload } from "./api";
import { Modal, Button } from "./common";
import { IconButton } from "./Icon";

const MODES = [
  { multiple: false, name: "Chọn một", description: "Mỗi thư bảo lãnh chỉ có một giá trị" },
  { multiple: true, name: "Chọn nhiều", description: "Mỗi thư bảo lãnh có thể có nhiều giá trị" },
];

/** Manages the values allowed in the form. Every change is saved immediately. */
export function CategoryPage(p: { notify: (s: string, error?: boolean) => void }) {
  const [list, setList] = useState<Category[] | null>(null);
  const [key, setKey] = useState("");
  const reload = useCallback(() => {
    call<Category[]>("list_categories", { withCounts: true }).then(setList, (e) => p.notify(String(e), true));
  }, [p.notify]);
  useAutoReload(reload);
  const d = list?.find((x) => x.key === key) ?? list?.[0];

  return (
    <main className="split-page">
      <nav aria-label="Danh mục">
        <h2>Danh mục</h2>
        {list?.map((x) => (
          <button key={x.key} aria-current={x === d ? "true" : undefined} onClick={() => setKey(x.key)}>
            {x.name} <span>{x.values.length}</span>
          </button>
        ))}
      </nav>
      {d ? <CategoryDetail key={d.key} d={d} notify={p.notify} /> : <p className="empty">Đang tải…</p>}
    </main>
  );
}

function CategoryDetail({ d, notify }: { d: Category; notify: (s: string, error?: boolean) => void }) {
  const [newName, setNewName] = useState("");
  const [addError, setAddError] = useState("");
  const [modeError, setModeError] = useState("");
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState<{ id: number; name: string; error: string } | null>(null);
  const [removing, setRemoving] = useState<{ g: CategoryValue; error: string } | null>(null);
  const newInputRef = useRef<HTMLInputElement>(null);
  const editInputRef = useRef<HTMLInputElement>(null);
  useEffect(() => editInputRef.current?.select(), [editing?.id]);

  const run = async (f: () => Promise<void>, onError: (e: string) => void) => {
    setBusy(true);
    try {
      await f();
    } catch (e) {
      onError(String(e));
    }
    setBusy(false);
  };
  const add = (e: FormEvent) => {
    e.preventDefault();
    run(async () => {
      await call("add_category_value", { key: d.key, name: newName });
      setNewName("");
      setAddError("");
    }, setAddError).then(() => newInputRef.current?.focus());
  };
  const changeMode = (multiple: boolean) =>
    run(async () => {
      await call("set_category_multiple", { key: d.key, multiple });
      setModeError("");
    }, setModeError);
  const saveName = (g: CategoryValue) => {
    if (editing!.name.trim() === g.name) return setEditing(null);
    run(async () => {
      await call("rename_category_value", { id: g.id, name: editing!.name });
      setEditing(null);
      notify("Đã đổi tên");
    }, (error) => setEditing((s) => s && { ...s, error }));
  };
  const confirmRemove = () =>
    run(async () => {
      await call("remove_category_value", { id: removing!.g.id });
      setRemoving(null);
      notify(`Đã xóa "${removing!.g.name}" khỏi danh mục ${d.name}`);
    }, (error) => setRemoving((x) => x && { ...x, error }));

  const usageText = (g: CategoryValue) => {
    const s = [g.in_use && `${formatNumber(g.in_use)} thư`, g.deleted && `${formatNumber(g.deleted)} thư đã xóa`].filter(Boolean);
    return s.length ? s.join(", ") : "Chưa dùng";
  };

  return (
    <section>
      <h2>{d.name}</h2>

      <fieldset className="mode-picker" disabled={busy}>
        <legend>Cách chọn trong form</legend>
        {MODES.map((k) => (
          <label key={k.name} className={d.multiple === k.multiple ? "selected" : ""}>
            <input type="radio" name={`mode-${d.key}`} checked={d.multiple === k.multiple} onChange={() => changeMode(k.multiple)} />
            <span>
              <b>{k.name}</b>
              <small>{k.description}</small>
            </span>
          </label>
        ))}
        {modeError && <small className="error" role="alert">{modeError}</small>}
      </fieldset>

      <form className={addError ? "add-value invalid" : "add-value"} onSubmit={add}>
        <label htmlFor="new-value">Thêm giá trị</label>
        <div>
          <input
            id="new-value"
            ref={newInputRef}
            value={newName}
            placeholder="Nhập tên rồi nhấn Enter"
            onChange={(e) => {
              setNewName(e.target.value);
              setAddError("");
            }}
          />
          <button className="primary" disabled={busy || !newName.trim()}>Thêm</button>
        </div>
        {addError && <small className="error" role="alert">{addError}</small>}
      </form>

      {d.values.length === 0 && <p className="empty">Chưa có giá trị nào. Thêm giá trị đầu tiên ở ô phía trên.</p>}
      <ul className="value-list">
        {d.values.map((g) =>
          editing?.id === g.id ? (
            <li key={g.id} className={editing.error ? "invalid" : ""}>
              <form onSubmit={(e) => { e.preventDefault(); saveName(g); }} onKeyDown={(e) => e.key === "Escape" && setEditing(null)}>
                <input
                  ref={editInputRef}
                  autoFocus
                  aria-label={`Tên mới của ${g.name}`}
                  value={editing.name}
                  onChange={(e) => setEditing({ ...editing, name: e.target.value, error: "" })}
                />
                <button className="primary" disabled={busy || !editing.name.trim()}>Lưu</button>
                <button type="button" onClick={() => setEditing(null)}>Hủy</button>
              </form>
              {editing.error ? <small className="error" role="alert">{editing.error}</small>
                : g.in_use + g.deleted > 0 && <small>Tên mới sẽ hiện trong {usageText(g)}.</small>}
            </li>
          ) : (
            <li key={g.id}>
              <span>{g.name}</span>
              <small>{usageText(g)}</small>
              <IconButton icon="edit" name="Sửa" label={`Sửa ${g.name}`} onClick={() => setEditing({ id: g.id, name: g.name, error: "" })} />
              <IconButton icon="delete" name="Xóa" label={`Xóa ${g.name}`} className="red" onClick={() => setRemoving({ g, error: "" })} />
            </li>
          ),
        )}
      </ul>

      {removing && (
        <Modal
          danger
          title="Xóa giá trị?"
          keepOnEscape={busy}
          onClose={() => setRemoving(null)}
          error={removing.error}
          actions={
            removing.error ? (
              <button autoFocus onClick={() => setRemoving(null)}>Đóng</button>
            ) : (
              <>
                <button autoFocus disabled={busy} onClick={() => setRemoving(null)}>Hủy</button>
                <Button className="danger" loading={busy} onClick={confirmRemove}>{busy ? "Đang kiểm tra…" : "Xóa"}</Button>
              </>
            )
          }
        >
          <p>Xóa <b>{removing.g.name}</b> khỏi danh mục {d.name}? Sau khi xóa, form sẽ không còn giá trị này để chọn.</p>
          {!removing.error && <small>Chỉ xóa được khi không có thư bảo lãnh nào đang dùng, kể cả thư ở trang Đã xóa.</small>}
        </Modal>
      )}
    </section>
  );
}
