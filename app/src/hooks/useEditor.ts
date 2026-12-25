import { useCallback, useRef, useState } from "react";
import {
  DEFAULT_STUDIO_FRAME,
  type ActiveCapture,
  type AnnotationItem,
  type CropBox,
  type StudioFrameConfig,
} from "../types/snapclip";
import { rotateAnnotations90Cw, translateAnnotationsForCrop } from "../utils/annotations";
import { cropBaseImage, renderFlattenedPng, rotateImage90Cw } from "../utils/canvasExport";
import { dataUrlByteSize, loadImage } from "../utils/image";

const MAX_UNDO_STEPS = 40;

interface EditorSnapshot {
  capture: ActiveCapture;
  annotations: AnnotationItem[];
}

export function useEditor(showToast: (message: string) => void) {
  const [capture, setCapture] = useState<ActiveCapture | null>(null);
  const [annotations, setAnnotations] = useState<AnnotationItem[]>([]);
  const [undoStack, setUndoStack] = useState<EditorSnapshot[]>([]);
  const [redoStack, setRedoStack] = useState<EditorSnapshot[]>([]);
  const [cropBox, setCropBox] = useState<CropBox | null>(null);
  const [frameConfig, setFrameConfig] = useState<StudioFrameConfig>(DEFAULT_STUDIO_FRAME);
  const decoded = useRef<{ img: HTMLImageElement; url: string } | null>(null);

  const rememberImage = useCallback((img: HTMLImageElement, url: string) => {
    decoded.current = { img, url };
  }, []);

  const baseImageOf = useCallback(
    async (target: ActiveCapture): Promise<HTMLImageElement> => {
      const known = decoded.current;
      if (known && known.url === target.dataUrl && known.img.complete && known.img.naturalWidth > 0) {
        return known.img;
      }
      const img = await loadImage(target.dataUrl, "Failed to decode capture image");
      rememberImage(img, target.dataUrl);
      return img;
    },
    [rememberImage]
  );

  const open = useCallback((next: ActiveCapture | null) => {
    setCapture(next);
    setAnnotations([]);
    setUndoStack([]);
    setRedoStack([]);
    setCropBox(null);
  }, []);

  const rememberStep = useCallback((step: EditorSnapshot) => {
    setUndoStack((steps) => [...steps.slice(1 - MAX_UNDO_STEPS), step]);
    setRedoStack([]);
  }, []);

  const changeAnnotations = useCallback(
    (next: AnnotationItem[], undoable = true) => {
      if (undoable && capture) rememberStep({ capture, annotations });
      setAnnotations(next);
    },
    [annotations, capture, rememberStep]
  );

  const show = useCallback((step: EditorSnapshot) => {
    setCapture(step.capture);
    setAnnotations(step.annotations);
    setCropBox(null);
  }, []);

  const undo = useCallback(() => {
    const previous = undoStack.at(-1);
    if (!previous || !capture) return;
    setUndoStack((steps) => steps.slice(0, -1));
    setRedoStack((steps) => [...steps, { capture, annotations }]);
    show(previous);
  }, [undoStack, annotations, capture, show]);

  const redo = useCallback(() => {
    const next = redoStack.at(-1);
    if (!next || !capture) return;
    setRedoStack((steps) => steps.slice(0, -1));
    setUndoStack((steps) => [...steps, { capture, annotations }]);
    show(next);
  }, [redoStack, annotations, capture, show]);

  const replacePicture = useCallback(
    (picture: { dataUrl: string; width: number; height: number }, nextAnnotations: AnnotationItem[]) => {
      if (!capture) return;
      rememberStep({ capture, annotations });
      setCapture({
        ...capture,
        width: picture.width,
        height: picture.height,
        dataUrl: picture.dataUrl,
        byteSize: dataUrlByteSize(picture.dataUrl),
      });
      setAnnotations(nextAnnotations);
      setCropBox(null);
    },
    [annotations, capture, rememberStep]
  );

  const applyCrop = useCallback(
    async (override?: CropBox) => {
      const area = override ?? cropBox;
      if (!area || !capture) return;
      try {
        const cropped = cropBaseImage(await baseImageOf(capture), area);
        if (!cropped) {
          showToast("Selection too small to crop");
          return;
        }
        replacePicture(cropped, translateAnnotationsForCrop(annotations, cropped.crop));
        showToast(`Cropped to ${cropped.width} × ${cropped.height}`);
      } catch (err) {
        showToast(`Crop failed: ${String(err)}`);
      }
    },
    [annotations, baseImageOf, capture, cropBox, replacePicture, showToast]
  );

  const rotate = useCallback(async () => {
    if (!capture) return;
    try {
      const base = await baseImageOf(capture);
      const heightBefore = base.naturalHeight || base.height;
      replacePicture(rotateImage90Cw(base), rotateAnnotations90Cw(annotations, heightBefore));
      showToast("Rotated 90° clockwise");
    } catch (err) {
      showToast(`Rotate failed: ${String(err)}`);
    }
  }, [annotations, baseImageOf, capture, replacePicture, showToast]);

  const flatten = useCallback(
    async (target: ActiveCapture) =>
      renderFlattenedPng(await baseImageOf(target), annotations, cropBox, frameConfig),
    [annotations, baseImageOf, cropBox, frameConfig]
  );

  return {
    capture,
    setCapture,
    annotations,
    changeAnnotations,
    cropBox,
    setCropBox,
    frameConfig,
    setFrameConfig,
    canUndo: undoStack.length > 0,
    canRedo: redoStack.length > 0,
    undo,
    redo,
    open,
    applyCrop,
    rotate,
    flatten,
    rememberImage,
  };
}
