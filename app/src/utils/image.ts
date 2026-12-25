export function loadImage(url: string, failure = "Image could not be decoded"): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(failure));
    img.src = url;
  });
}

export function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
}

export function pngBase64(dataUrl: string): string {
  return dataUrl.replace(/^data:image\/png;base64,/, "");
}

export function dataUrlByteSize(dataUrl: string): number {
  return Math.round((pngBase64(dataUrl).length * 3) / 4);
}
