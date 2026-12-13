declare module "pdfmake/js/qrEnc" {
  export interface QrCanvasRect {
    type: "rect";
    x: number;
    y: number;
    w: number;
    h: number;
    lineWidth: number;
    color: string;
  }

  export interface MeasuredQrNode {
    _canvas?: QrCanvasRect[];
    _width?: number;
    _height?: number;
  }

  const qrEnc: {
    measure: (node: Record<string, unknown>) => MeasuredQrNode;
  };

  export default qrEnc;
}
