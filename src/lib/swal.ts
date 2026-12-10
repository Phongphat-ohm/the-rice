import Swal from "sweetalert2";

const baseSwal = Swal.mixin({
  customClass: {
    popup: "therice-swal-popup",
    title: "therice-swal-title",
    htmlContainer: "therice-swal-html",
    actions: "therice-swal-actions",
    confirmButton: "therice-swal-confirm",
    cancelButton: "therice-swal-cancel",
  },
  buttonsStyling: false,
  reverseButtons: true,
});

const toast = Swal.mixin({
  toast: true,
  position: "bottom-end",
  showConfirmButton: false,
  timer: 3200,
  timerProgressBar: true,
  customClass: {
    popup: "therice-swal-popup !py-3 !px-4",
    title: "!text-sm !font-semibold !text-stone-900",
  },
});

export const swal = {
  toastSuccess: (title: string) =>
    toast.fire({ icon: "success", title }),

  toastError: (title: string) =>
    toast.fire({ icon: "error", title, timer: 4500 }),

  toastInfo: (title: string) =>
    toast.fire({ icon: "info", title }),

  alertSuccess: (title: string, text?: string) =>
    baseSwal.fire({
      icon: "success",
      title,
      text,
      confirmButtonText: "ตกลง",
    }),

  alertError: (title: string, text?: string) =>
    baseSwal.fire({
      icon: "error",
      title,
      text,
      confirmButtonText: "รับทราบ",
    }),

  confirm: async (opts: {
    title: string;
    text: string;
    confirmText?: string;
    danger?: boolean;
  }): Promise<boolean> => {
    const res = await baseSwal.fire({
      icon: opts.danger ? "warning" : "question",
      title: opts.title,
      text: opts.text,
      showCancelButton: true,
      confirmButtonText: opts.confirmText ?? "ยืนยัน",
      cancelButtonText: "ยกเลิก",
      customClass: {
        popup: "therice-swal-popup",
        title: "therice-swal-title",
        htmlContainer: "therice-swal-html",
        actions: "therice-swal-actions",
        confirmButton: opts.danger ? "therice-swal-danger" : "therice-swal-confirm",
        cancelButton: "therice-swal-cancel",
      },
    });
    return res.isConfirmed;
  },

  promptReason: async (title: string, placeholder: string): Promise<string | null> => {
    const res = await baseSwal.fire({
      icon: "warning",
      title,
      input: "textarea",
      inputPlaceholder: placeholder,
      showCancelButton: true,
      confirmButtonText: "ยืนยันการยกเลิก",
      cancelButtonText: "ปิด",
      customClass: {
        popup: "therice-swal-popup",
        title: "therice-swal-title",
        actions: "therice-swal-actions",
        confirmButton: "therice-swal-danger",
        cancelButton: "therice-swal-cancel",
      },
      inputValidator: (value) => {
        if (!value || !value.trim()) {
          return "กรุณาระบุเหตุผลก่อนดำเนินการ";
        }
        return null;
      },
    });
    return res.isConfirmed ? String(res.value).trim() : null;
  },
};
