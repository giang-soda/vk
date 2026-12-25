import { getVersion } from "@tauri-apps/api/app";
import { type ReactNode, useEffect, useState } from "react";

/** When the app's behaviour changes, update the matching topic here. */
const TOPICS: { name: string; items: [string, ReactNode][] }[] = [
  {
    name: "Khi nào được nhắc",
    items: [
      ["Tắt máy thì có nhắc không?", "Không. Máy tắt, đang ngủ hoặc ứng dụng đã thoát thì không có thông báo nào được gửi. Khi máy bật và ứng dụng chạy lại, các lần nhắc bị lỡ sẽ được gửi bù."],
      ["Lỡ nhiều lần nhắc thì sao?", "Mỗi thư bảo lãnh chỉ nhắc bù một lần, theo lần nhắc gần nhất. Số ngày còn lại được tính theo hôm nay. Lỡ từ 2 thư trở lên thì email gửi bù được gộp lại."],
      ["Đóng cửa sổ có làm ngừng nhắc không?", "Không. Ứng dụng vẫn chạy ở khay hệ thống, cạnh đồng hồ. Bấm biểu tượng ở đó để mở lại. Chỉ khi bấm chuột phải và chọn Thoát thì mới ngừng nhắc."],
      ["Vì sao đã thoát mà ứng dụng tự chạy lại?", <>Windows kiểm tra mỗi 15 phút và mở lại ứng dụng để không sót lịch nhắc. Muốn tắt hẳn, bỏ chọn “Tự mở lại ứng dụng nếu bị tắt” trong Cấu hình.</>],
      ["Vì sao có lần nhắc ghi “Đã qua, sẽ không nhắc”?", "Giờ nhắc đó đã trôi qua trước khi bạn lưu, nên ứng dụng bỏ qua."],
      ["Lịch mặc định nhắc lúc nào?", "09:00 trước ngày hết hạn 12, 11 và 10 ngày. Thư còn dưới 10 ngày sẽ không được nhắc theo lịch này, hãy bấm “Thêm lần nhắc” để tự đặt ngày."],
      ["Đổi ngày hết hạn thì lịch nhắc có đổi theo không?", "Có, nếu lịch vẫn đúng mặc định. Lịch bạn đã tự chỉnh thì được giữ nguyên, hãy kiểm tra lại khi gia hạn."],
    ],
  },
  {
    name: "Thông báo trên màn hình",
    items: [
      ["Bấm vào toast hoặc “Xem chi tiết” thì sao?", "Ứng dụng mở đúng thư bảo lãnh đó và tính là đã xem. Nếu thư đã bị xóa thì chỉ xem được, không sửa được. Khi có hơn 3 thư đến giờ cùng lúc, chỉ có một toast chung và bấm vào toast đó chỉ mở ứng dụng."],
      ["Đóng cửa sổ nhắc bằng nút X có phải là đã xem không?", "Không. Ứng dụng sẽ nhắc lại sau 30 phút. Bấm “Đã xem” để dừng lần nhắc đó, các lần nhắc sau vẫn diễn ra."],
      ["Không thấy toast?", "Kiểm tra chế độ Không làm phiền của Windows. Có thể bấm “Lưu và thông báo thử trên Windows” trong Cấu hình để thử."],
    ],
  },
  {
    name: "Email",
    items: [
      ["Làm sao để nhận thông báo qua email?", "Phải cài đặt email trong trang Cấu hình: email gửi, mật khẩu ứng dụng và ít nhất một email nhận mặc định. Chưa cài đủ thì chỉ có thông báo trên màn hình máy này."],
      ["Cách cài đặt với Gmail", (
        <ol>
          <li>Bật <b>Xác minh 2 bước</b> cho tài khoản Google sẽ dùng để gửi, tại <code>myaccount.google.com/security</code>.</li>
          <li>Mở <code>myaccount.google.com/apppasswords</code>, đặt tên bất kỳ (ví dụ Soda) rồi bấm tạo. Chép lại mật khẩu 16 ký tự, vì Google chỉ hiện một lần.</li>
          <li>Trong trang Cấu hình, nhập máy chủ SMTP <code>smtp.gmail.com</code>, cổng <code>587</code>, email gửi là địa chỉ Gmail đó, và mật khẩu ứng dụng vừa chép.</li>
          <li>Thêm các địa chỉ cần nhận vào “Email nhận mặc định”.</li>
          <li>Bấm “Lưu và gửi email thử”, rồi kiểm tra hộp thư nhận, kể cả mục Thư rác.</li>
        </ol>
      )],
      ["Không tạo được mật khẩu ứng dụng?", "Thường là do chưa bật Xác minh 2 bước. Với email công ty dùng Google Workspace, quản trị viên cũng có thể đã tắt tính năng này."],
      ["Bấm “Đã xem” thì có còn email không?", "Có. Email và thông báo trên màn hình chạy riêng, xem trên máy không hủy email."],
      ["Gửi email lỗi thì sao?", "Ứng dụng tự gửi lại sau 1, 5, 15, 30 phút, rồi mỗi giờ một lần, trong khoảng 7 ngày ứng dụng chạy. Trang Danh sách sẽ hiện cảnh báo và nút “Gửi lại ngay”."],
      ["Nhiều thư đến giờ cùng lúc thì gửi mấy email?", "Một email. Từ 2 thư trở lên được gộp thành một bảng, thư gần hết hạn nhất ở trên, tối đa 100 thư. Nếu có thư dùng email nhận riêng thì mỗi nhóm người nhận có một email, nên không ai thấy thư không gửi cho mình."],
      ["Một người có bị nhận trùng không?", "Không. Địa chỉ có cả trong Cấu hình lẫn trong thư bảo lãnh chỉ nhận một email."],
      ["Mật khẩu ứng dụng là gì?", "Là mật khẩu 16 ký tự do Google cấp riêng cho ứng dụng, không phải mật khẩu đăng nhập Gmail. Cách tạo có trong trang Cấu hình."],
    ],
  },
  {
    name: "Danh sách và Đã xóa",
    items: [
      ["Mở nhanh một thư bảo lãnh", "Bấm đúp vào dòng để sửa, ở trang Đã xóa là để xem. Ghi chú dài chỉ hiện 2 dòng, rê chuột vào để xem đủ."],
      ["Tạo bản sao dùng khi nào?", "Khi thư mới gần giống thư đã có. Bản sao được lưu ngay kèm lịch nhắc rồi mở ra để sửa, nên nếu không cần nữa thì hãy bấm Xóa trong form. Bấm Hủy thì bản sao vẫn còn và vẫn được nhắc hạn."],
      ["Lọc có cần gõ dấu không?", "Không. Gõ “hoa binh” vẫn tìm được “Hòa Bình”, không phân biệt chữ hoa chữ thường."],
      ["Vì sao ẩn cột thì danh sách thay đổi?", "Ẩn một cột sẽ bỏ luôn lọc và sắp xếp của cột đó. Ẩn “Bộ lọc” thì bỏ mọi lọc đang dùng."],
      ["Dòng “Tổng” ở cuối bảng tính trên những thư nào?", "Mọi thư của danh sách đang xem, gồm cả các trang khác. HĐ còn hạn, HĐ hết hạn và Đã xóa tính riêng. Khi lọc thì chỉ tính các thư khớp bộ lọc."],
      ["Ngày nhắc gia hạn lấy từ đâu?", "Là ngày giờ của lần nhắc sắp tới trong lịch nhắc, hoặc lần cuối nếu đã nhắc hết. Muốn đổi, hãy sửa lịch nhắc."],
      ["Khi nào hiện chữ đỏ “Còn … ngày”?", "Từ 12 ngày trước ngày hết hạn, cùng lúc với lần nhắc mặc định đầu tiên. Chữ này có ở danh sách và trong form."],
      ["Đúng ngày hết hạn thì nằm ở đâu?", "Vẫn ở “HĐ còn hạn”. Sang ngày hôm sau mới chuyển qua “HĐ hết hạn”."],
      ["Xóa rồi có lấy lại được không?", "Được, trong 30 ngày, ở trang Đã xóa. Trong thời gian đó thư không được nhắc. Khi khôi phục, các lần nhắc đã trôi qua không được nhắc bù."],
    ],
  },
  {
    name: "Danh mục và Excel",
    items: [
      ["Vì sao không xóa được một giá trị trong Danh mục?", "Vẫn còn thư bảo lãnh đang dùng, kể cả thư ở trang Đã xóa. Đổi giá trị của các thư đó, hoặc xóa vĩnh viễn, rồi xóa lại."],
      ["Đổi tên giá trị trong Danh mục", "Tên mới hiện ngay ở mọi thư đang dùng giá trị đó."],
      ["Nhập Excel có bị trùng không?", "Không. Dòng có số thư bảo lãnh đã có trong sổ sẽ được bỏ qua. Trước khi nhập, ứng dụng liệt kê dòng trùng, dòng lỗi và giá trị mới sẽ thêm vào Danh mục."],
      ["Cột “Ngày nhắc gia hạn” trong file Excel", "Chỉ chứa một lần nhắc, gồm ngày và giờ. Chỉ có ngày thì nhắc lúc 09:00."],
      ["Cột “Lịch nhắc thêm” và “Email nhận thêm” trong file Excel", "Không bắt buộc. Mỗi ô có thể có nhiều giá trị, cách nhau bằng dấu chấm phẩy, ví dụ “10/01/2027 08:30; 15/01/2027”. Lần nhắc chỉ có ngày thì nhắc lúc 09:00."],
      ["Nhập Excel có tự đặt lịch nhắc không?", "Chỉ lấy lịch có trong file. Muốn thêm 3 lần nhắc mặc định thì đánh dấu ô đó trong hộp thoại nhập."],
      ["Cột “Ghi chú” trong file Excel", "Không bắt buộc. File không có cột này, hoặc ô để trống, vẫn nhập bình thường. Mỗi ghi chú tối đa 1000 ký tự."],
      ["File Excel xuất ra có đủ thông tin không?", "Có đủ thông tin của từng thư, gồm cả lịch nhắc và email nhận thêm. Không gồm thư ở trang Đã xóa, trang Cấu hình và các giá trị Danh mục chưa thư nào dùng."],
    ],
  },
  {
    name: "Sao lưu và nhiều máy",
    items: [
      ["Sao lưu dữ liệu", "Ở trang Danh sách, bấm “Xuất Excel”, chọn “Tất cả, gồm còn hạn và hết hạn”, rồi cất file ở nơi an toàn. Nên làm định kỳ."],
      ["Chuyển sang máy khác", (
        <ol>
          <li>Ở máy cũ, xuất Excel như mục Sao lưu dữ liệu, rồi chép file sang máy mới.</li>
          <li>Ở máy mới, cài ứng dụng rồi nhập lại Cấu hình, gồm cả mật khẩu ứng dụng email.</li>
          <li>Nếu Danh mục ở máy cũ để “Chọn nhiều” thì chọn giống vậy ở máy mới.</li>
          <li>Bấm “Nhập Excel” ở trang Danh sách và chọn file đó. Lịch nhắc và email nhận thêm được giữ nguyên.</li>
          <li>Gỡ ứng dụng ở máy cũ nếu không dùng nữa, để người nhận không bị nhắc trùng.</li>
        </ol>
      )],
      ["Cài trên nhiều máy thì sao?", "Các máy không tự đồng bộ. Nếu hai máy có cùng dữ liệu, mỗi máy sẽ tự gửi email, người nhận sẽ bị trùng."],
      ["Cập nhật phiên bản mới", "Chạy bộ cài mới, không cần gỡ bản cũ. Dữ liệu được giữ nguyên."],
    ],
  },
];

export function HelpPage() {
  /** -1 is the introduction. */
  const [selected, setSelected] = useState(-1);
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion().then(setVersion, () => {});
  }, []);
  const n = TOPICS[selected];

  return (
    <main className="split-page">
      <nav aria-label="Trợ giúp">
        <h2>Trợ giúp</h2>
        {["Giới thiệu", ...TOPICS.map((x) => x.name)].map((name, i) => (
          <button key={name} aria-current={selected === i - 1 ? "true" : undefined} onClick={() => setSelected(i - 1)}>{name}</button>
        ))}
      </nav>
      {n ? (
        <section key={n.name} className="help">
          <h2>{n.name}</h2>
          <dl>
            {n.items.map(([question, answer]) => <div key={question}><dt>{question}</dt><dd>{answer}</dd></div>)}
          </dl>
        </section>
      ) : (
        <section key="intro" className="help">
          <h2>Soda - Sổ theo dõi thư bảo lãnh</h2>
          {version && <small>Phiên bản {version}</small>}
          <p>
            Ứng dụng quản lý thư bảo lãnh của các hợp đồng và nhắc trước khi thư hết hạn, qua email, toast của Windows và
            cửa sổ nhắc luôn nổi trên màn hình.
          </p>
          <div className="callout">
            <b>Máy phải bật và ứng dụng phải đang chạy thì mới nhắc được.</b>
            <p>Nếu máy tắt lúc đến giờ, thông báo và email sẽ được gửi bù khi máy bật và ứng dụng chạy lại.</p>
          </div>
          <h3>Bắt đầu</h3>
          <ol>
            <li>Vào <b>Cấu hình</b>, nhập email gửi, mật khẩu ứng dụng và email nhận, rồi bấm “Lưu và gửi email thử”.</li>
            <li>Vào <b>Danh sách</b>, bấm “Thêm thư bảo lãnh” hoặc “Nhập Excel”.</li>
            <li>Đặt lịch nhắc cho từng thư. Thư không có lịch nhắc sẽ không được nhắc.</li>
          </ol>
        </section>
      )}
    </main>
  );
}
