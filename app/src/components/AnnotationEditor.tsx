import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MutableRefObject,
} from "react";
import {
  FRAME_PADDING_PX,
  STUDIO_BACKDROPS,
  type ActiveCapture,
  type AnnotationItem,
  type AnnotationTool,
  type CaptureActionMode,
  type CropBox,
  type StudioFrameConfig,
} from "../types/snapclip";
import { clampCropBox, drawAnnotationsOnContext } from "../utils/canvasExport";
import {
  dragAnnotation,
  fitText,
  isTyping,
  magnifierZoom,
  makeMagnifier,
  newAnnotationId,
  pickAnnotation,
  resizeAnnotation,
  setMagnifierZoom,
  type HandleId,
  type Point,
} from "../utils/annotations";
import { addRecentColor, rgbToHex } from "../utils/color";
import { drawCropShade, drawDraft, isUsableCrop } from "../utils/editorCanvas";
import {
  dragCrop,
  extendPenStroke,
  isWorthKeeping,
  nextStepNumber,
  straightenEnd,
  type CropDrag,
  type CropHandle,
} from "../utils/editorDrag";
import { BLUR_DEFAULT_STRENGTH, BLUR_MAX_STRENGTH, BLUR_MIN_STRENGTH } from "../utils/redaction";
import { CropOverlay } from "./editor/CropOverlay";
import { EditorFooter } from "./editor/EditorFooter";
import { SelectionOverlay } from "./editor/SelectionOverlay";
import { TextDialog } from "./editor/TextDialog";
import { ToolRail } from "./editor/ToolRail";
import { ToolOptions, type DrawStyle } from "./ToolOptions";

interface EditDrag {
  original: AnnotationItem;
  current: AnnotationItem;
  handle: HandleId | null;
  from: Point;
}

interface TextModal {
  id?: string;
  x: number;
  y: number;
  value: string;
}

interface AnnotationEditorProps {
  capture: ActiveCapture;
  annotations: AnnotationItem[];
  activeTool: AnnotationTool;
  cropBox: CropBox | null;
  canUndo: boolean;
  canRedo: boolean;
  defaultBlurStrength: number;
  pinned: boolean;
  copiedFlash: boolean;
  frameConfig: StudioFrameConfig;
  commitTextRef: MutableRefObject<(() => boolean) | null>;
  onFrameConfigChange: (next: StudioFrameConfig) => void;
  onToolChange: (tool: AnnotationTool) => void;
  onAnnotationsChange: (next: AnnotationItem[], pushHistory?: boolean) => void;
  onCropBoxChange: (crop: CropBox | null) => void;
  onApplyCrop: (overrideCrop?: CropBox) => void;
  onRotate90: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onImageLoaded: (img: HTMLImageElement, url: string) => void;
  onCopy: () => void;
  onSave: () => void;
  onTogglePin: () => void;
  onDeleteCapture: () => void;
  onNewCapture: (mode: CaptureActionMode) => void;
  onOpenFilePicker: () => void;
}

function clampStrength(v: number): number {
  return Math.max(BLUR_MIN_STRENGTH, Math.min(BLUR_MAX_STRENGTH, v || BLUR_DEFAULT_STRENGTH));
}

function zoomToFit(stage: HTMLElement, img: HTMLImageElement): number {
  const rect = stage.getBoundingClientRect();
  const availW = Math.max(320, rect.width - 140);
  const availH = Math.max(240, rect.height - 110);
  const fit = Math.min(1, availW / img.width, availH / img.height);
  return Math.max(0.25, Math.round(fit * 20) / 20);
}

export function AnnotationEditor({
  capture,
  annotations,
  activeTool,
  cropBox,
  canUndo,
  canRedo,
  defaultBlurStrength,
  pinned,
  copiedFlash,
  frameConfig,
  commitTextRef,
  onFrameConfigChange,
  onToolChange,
  onAnnotationsChange,
  onCropBoxChange,
  onApplyCrop,
  onRotate90,
  onUndo,
  onRedo,
  onImageLoaded,
  onCopy,
  onSave,
  onTogglePin,
  onDeleteCapture,
  onNewCapture,
  onOpenFilePicker,
}: AnnotationEditorProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const staticLayerRef = useRef<HTMLCanvasElement | null>(null);
  const rafIdRef = useRef<number | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const imageRef = useRef<HTMLImageElement | null>(null);
  const onImageLoadedRef = useRef(onImageLoaded);
  onImageLoadedRef.current = onImageLoaded;

  const cropDragRef = useRef<CropDrag | null>(null);
  const draftRef = useRef<AnnotationItem | null>(null);
  const draftCropRef = useRef<CropBox | null>(null);
  const editDragRef = useRef<EditDrag | null>(null);
  const lensStartRef = useRef<Point>({ x: 0, y: 0 });

  const [style, setStyle] = useState<DrawStyle>({
    color: "#EF4444",
    strokeWidth: 4,
    redactionMode: "blur",
    blurStrength: clampStrength(defaultBlurStrength),
    fontFamily: "Segoe UI",
    fontSize: 28,
    bold: true,
    textStyle: "box",
    zoom: 3,
  });
  const [zoom, setZoom] = useState<number>(1);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [hoverMove, setHoverMove] = useState<boolean>(false);
  const [draft, setDraft] = useState<AnnotationItem | null>(null);
  const [draftCrop, setDraftCrop] = useState<CropBox | null>(null);
  const [editDrag, setEditDrag] = useState<EditDrag | null>(null);
  const [pickingColor, setPickingColor] = useState(false);
  const [colorUnderMouse, setColorUnderMouse] = useState<string | null>(null);
  const [isDrawing, setIsDrawing] = useState(false);
  const [textModal, setTextModal] = useState<TextModal | null>(null);
  const [imgVersion, setImgVersion] = useState(0);

  draftRef.current = draft;
  draftCropRef.current = draftCrop;
  editDragRef.current = editDrag;

  useEffect(() => {
    setStyle((s) => ({ ...s, blurStrength: clampStrength(defaultBlurStrength) }));
  }, [defaultBlurStrength]);

  useEffect(() => {
    if (activeTool !== "select") {
      setHoverMove(false);
      setSelectedId(null);
    }
    setPickingColor(false);
  }, [activeTool]);

  useEffect(() => {
    setSelectedId(null);
  }, [capture.id, capture.name]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (textModal) return;
      if (isTyping(e.target) || document.querySelector("[data-blocks-shortcuts]")) return;
      if (e.key === "Escape" && document.querySelector("[data-closes-with-esc]")) return;
      if (e.key === "Escape" && (pickingColor || (selectedId && activeTool === "select"))) {
        e.preventDefault();
        e.stopPropagation();
        if (pickingColor) setPickingColor(false);
        else setSelectedId(null);
        return;
      }

      const activeCrop = draftCropRef.current ?? cropBox;
      if (isUsableCrop(activeCrop)) {
        if (e.key === "Enter") {
          e.preventDefault();
          e.stopPropagation();
          setDraftCrop(null);
          cropDragRef.current = null;
          setIsDrawing(false);
          onApplyCrop(activeCrop);
          return;
        }
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          setDraftCrop(null);
          cropDragRef.current = null;
          setIsDrawing(false);
          onCropBoxChange(null);
          return;
        }
      }

      if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selectedId &&
        activeTool === "select" &&
        annotations.some((a) => a.id === selectedId)
      ) {
        e.preventDefault();
        onAnnotationsChange(
          annotations.filter((a) => a.id !== selectedId),
          true
        );
        setSelectedId(null);
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [selectedId, annotations, onAnnotationsChange, textModal, cropBox, onApplyCrop, onCropBoxChange, activeTool, pickingColor]);

  useEffect(() => {
    let cancelled = false;
    const url = capture.dataUrl;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      imageRef.current = img;
      onImageLoadedRef.current(img, url);
      setImgVersion((v) => v + 1);
      if (stageRef.current) setZoom(zoomToFit(stageRef.current, img));
    };
    img.src = url;
    return () => {
      cancelled = true;
    };
  }, [capture.dataUrl]);

  const renderedAnnotations = useMemo(() => {
    const items = editDrag
      ? annotations.map((a) => (a.id === editDrag.current.id ? editDrag.current : a))
      : annotations;
    return draft?.tool === "magnify" ? [...items, draft] : items;
  }, [annotations, editDrag, draft]);

  const selected =
    (activeTool === "select" && renderedAnnotations.find((a) => a.id === selectedId)) || null;

  const lastEditRef = useRef({ key: "", at: 0 });
  useEffect(() => {
    const startNew = () => {
      lastEditRef.current.key = "";
    };
    window.addEventListener("pointerdown", startNew, true);
    return () => window.removeEventListener("pointerdown", startNew, true);
  }, []);
  const updateSelected = (change: (item: AnnotationItem) => AnnotationItem, key: string) => {
    if (!selected) return;
    const now = Date.now();
    const last = lastEditRef.current;
    const editKey = `${selected.id}:${key}`;
    const sameEdit = last.key === editKey && now - last.at < 900;
    lastEditRef.current = { key: editKey, at: now };
    onAnnotationsChange(
      annotations.map((a) => (a.id === selected.id ? change(a) : a)),
      !sameEdit
    );
  };

  const shownStyle: DrawStyle = selected
    ? {
        color: selected.color,
        strokeWidth: selected.strokeWidth,
        redactionMode: selected.redactionMode ?? style.redactionMode,
        blurStrength: selected.blurStrength ?? style.blurStrength,
        fontFamily: selected.fontFamily ?? style.fontFamily,
        fontSize: selected.fontSize ?? style.fontSize,
        bold: selected.bold ?? style.bold,
        textStyle: selected.textStyle ?? style.textStyle,
        zoom: selected.tool === "magnify" ? magnifierZoom(selected) : style.zoom,
      }
    : style;

  const changeStyle = (patch: Partial<DrawStyle>) => {
    if (!selected) {
      setStyle((s) => ({ ...s, ...patch }));
      return;
    }
    updateSelected((item) => {
      const { zoom: lensZoom, ...rest } = patch;
      let next: AnnotationItem = { ...item, ...rest };
      if (item.tool === "text") next = fitText(next);
      if (item.tool === "step" && patch.strokeWidth) next.radius = undefined;
      if (lensZoom) next = setMagnifierZoom(next, lensZoom, capture.width, capture.height);
      return next;
    }, Object.keys(patch).join());
  };

  const deleteSelected = () => {
    onAnnotationsChange(
      annotations.filter((a) => a.id !== selectedId),
      true
    );
    setSelectedId(null);
  };

  const clearAll = () => {
    onAnnotationsChange([], true);
    setSelectedId(null);
  };

  const openText = (item: AnnotationItem) => {
    onToolChange("select");
    setSelectedId(item.id);
    setTextModal({ id: item.id, x: item.x1, y: item.y1, value: item.text ?? "" });
  };

  useEffect(() => {
    const img = imageRef.current;
    if (!img) return;
    if (!staticLayerRef.current) {
      staticLayerRef.current = document.createElement("canvas");
    }
    const cache = staticLayerRef.current;
    if (cache.width !== img.width || cache.height !== img.height) {
      cache.width = img.width;
      cache.height = img.height;
    }
    const layer2d = cache.getContext("2d", { willReadFrequently: true });
    if (!layer2d) return;
    layer2d.clearRect(0, 0, cache.width, cache.height);
    layer2d.drawImage(img, 0, 0);
    drawAnnotationsOnContext(layer2d, renderedAnnotations);
  }, [renderedAnnotations, imgVersion]);

  useEffect(() => {
    const renderFrame = () => {
      rafIdRef.current = null;
      const canvas = canvasRef.current;
      const cache = staticLayerRef.current;
      const img = imageRef.current;
      if (!canvas || !cache || !img) return;

      if (canvas.width !== img.width || canvas.height !== img.height) {
        canvas.width = img.width;
        canvas.height = img.height;
      }
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(cache, 0, 0);

      if (draft) drawDraft(ctx, cache, draft);

      const activeCrop = draftCrop ?? cropBox;
      if (isUsableCrop(activeCrop)) drawCropShade(ctx, activeCrop, zoom);
    };

    if (rafIdRef.current !== null) {
      window.cancelAnimationFrame(rafIdRef.current);
    }
    rafIdRef.current = window.requestAnimationFrame(renderFrame);
    return () => {
      if (rafIdRef.current !== null) {
        window.cancelAnimationFrame(rafIdRef.current);
        rafIdRef.current = null;
      }
    };
  }, [renderedAnnotations, draft, cropBox, draftCrop, imgVersion, zoom]);

  const clientToCanvasCoords = useCallback((clientX: number, clientY: number) => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    const rect = canvas.getBoundingClientRect();
    const scaleX = rect.width > 0 ? canvas.width / rect.width : 1;
    const scaleY = rect.height > 0 ? canvas.height / rect.height : 1;
    return {
      x: Math.max(0, Math.min(canvas.width, (clientX - rect.left) * scaleX)),
      y: Math.max(0, Math.min(canvas.height, (clientY - rect.top) * scaleY)),
    };
  }, []);

  const toCanvasCoords = useCallback(
    (e: React.MouseEvent) => clientToCanvasCoords(e.clientX, e.clientY),
    [clientToCanvasCoords]
  );

  const finishInteraction = useCallback(() => {
    const cropDrag = cropDragRef.current;
    if (cropDrag) {
      cropDragRef.current = null;
      setIsDrawing(false);
      const drawnCrop = draftCropRef.current;
      const canvas = canvasRef.current;
      const imgW = canvas ? canvas.width : capture.width;
      const imgH = canvas ? canvas.height : capture.height;
      const clamped = clampCropBox(drawnCrop, imgW, imgH);
      if (clamped) {
        onCropBoxChange(clamped);
      } else if (cropDrag.kind === "create") {
        onCropBoxChange(null);
      }
      setDraftCrop(null);
      return;
    }

    const drag = editDragRef.current;
    if (drag) {
      editDragRef.current = null;
      setEditDrag(null);
      setIsDrawing(false);
      if (drag.current !== drag.original) {
        lastEditRef.current.key = "";
        onAnnotationsChange(
          annotations.map((a) => (a.id === drag.current.id ? drag.current : a)),
          true
        );
      }
      return;
    }

    const drawing = draftRef.current;
    if (drawing) {
      setIsDrawing(false);
      if (isWorthKeeping(drawing)) {
        onAnnotationsChange([...annotations, drawing], true);
        if (drawing.tool === "magnify") {
          onToolChange("select");
          setSelectedId(drawing.id);
        }
      }
      setDraft(null);
      return;
    }

    setIsDrawing(false);
  }, [annotations, capture.width, capture.height, onAnnotationsChange, onCropBoxChange, onToolChange]);

  useEffect(() => {
    if (!isDrawing) return;

    const onWindowMouseMove = (e: MouseEvent) => {
      const pt = clientToCanvasCoords(e.clientX, e.clientY);

      const cropDrag = cropDragRef.current;
      if (cropDrag) {
        const canvas = canvasRef.current;
        setDraftCrop(dragCrop(cropDrag, pt, canvas ?? capture));
        return;
      }

      const drag = editDragRef.current;
      if (drag) {
        const { original, handle, from } = drag;
        const [dx, dy] = [pt.x - from.x, pt.y - from.y];
        if (!handle && drag.current === original && Math.hypot(dx, dy) * zoom < 3) return;
        const current = handle
          ? resizeAnnotation(original, handle, pt, e.shiftKey, capture.width, capture.height)
          : dragAnnotation(original, from, dx, dy);
        setEditDrag({ ...drag, current });
        return;
      }

      const drawing = draftRef.current;
      if (!drawing) return;
      if (drawing.tool === "pen") {
        const longer = extendPenStroke(drawing, pt);
        if (longer) setDraft(longer);
      } else if (drawing.tool === "magnify") {
        setDraft(makeMagnifier(drawing, lensStartRef.current, pt, style.zoom, capture.width, capture.height));
      } else {
        const end = e.shiftKey ? straightenEnd(drawing, pt) : pt;
        setDraft({ ...drawing, x2: end.x, y2: end.y });
      }
    };

    const onWindowMouseUp = () => {
      finishInteraction();
    };

    window.addEventListener("mousemove", onWindowMouseMove);
    window.addEventListener("mouseup", onWindowMouseUp);
    return () => {
      window.removeEventListener("mousemove", onWindowMouseMove);
      window.removeEventListener("mouseup", onWindowMouseUp);
    };
  }, [isDrawing, clientToCanvasCoords, finishInteraction, capture.width, capture.height, zoom, style.zoom]);

  const startEditDrag = (item: AnnotationItem, handle: HandleId | null, from: Point) => {
    const drag: EditDrag = { original: item, current: item, handle, from };
    editDragRef.current = drag;
    setEditDrag(drag);
    setIsDrawing(true);
  };

  const readColorAt = (p: Point): string | null => {
    const layer = staticLayerRef.current;
    const x = Math.min(Math.floor(p.x), (layer?.width ?? 1) - 1);
    const y = Math.min(Math.floor(p.y), (layer?.height ?? 1) - 1);
    const px = layer?.getContext("2d")?.getImageData(x, y, 1, 1).data;
    return px ? rgbToHex(px[0], px[1], px[2]) : null;
  };

  const handleMouseDown = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (e.button !== 0) return;
    const pt = toCanvasCoords(e);

    if (pickingColor) {
      const hex = readColorAt(pt);
      if (hex) {
        changeStyle({ color: hex });
        addRecentColor(hex);
      }
      setPickingColor(false);
      return;
    }

    if (activeTool === "select") {
      const hit = pickAnnotation(annotations, pt, 8 / zoom);
      setSelectedId(hit ? hit.id : null);
      if (hit) startEditDrag(hit, null, pt);
      return;
    }

    if (activeTool === "step") {
      const item: AnnotationItem = {
        id: newAnnotationId(),
        tool: "step",
        x1: pt.x,
        y1: pt.y,
        x2: pt.x,
        y2: pt.y,
        color: style.color,
        strokeWidth: style.strokeWidth,
        stepNumber: nextStepNumber(annotations),
      };
      onAnnotationsChange([...annotations, item], true);
      return;
    }

    if (activeTool === "text") {
      const texts = annotations.filter((a) => a.tool === "text");
      const existing = pickAnnotation(texts, pt, 0);
      e.preventDefault();
      if (existing) openText(existing);
      else setTextModal({ x: pt.x, y: pt.y, value: "" });
      return;
    }

    if (activeTool === "crop") {
      cropDragRef.current = { kind: "create", anchorX: pt.x, anchorY: pt.y };
      setIsDrawing(true);
      setDraftCrop({ x: Math.round(pt.x), y: Math.round(pt.y), width: 0, height: 0 });
      return;
    }

    setIsDrawing(true);
    lensStartRef.current = pt;
    const item: AnnotationItem = {
      id: newAnnotationId(),
      tool: activeTool,
      x1: pt.x,
      y1: pt.y,
      x2: pt.x,
      y2: pt.y,
      color: style.color,
      strokeWidth: style.strokeWidth,
      redactionMode: activeTool === "blur" ? style.redactionMode : undefined,
      blurStrength: activeTool === "blur" ? style.blurStrength : undefined,
      points: activeTool === "pen" ? [{ x: pt.x, y: pt.y }] : undefined,
    };
    setDraft(item);
  };

  const handleCanvasHover = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (pickingColor) {
      setColorUnderMouse(readColorAt(toCanvasCoords(e)));
      return;
    }
    if (isDrawing || activeTool !== "select") return;
    const pt = toCanvasCoords(e);
    const hit = pickAnnotation(annotations, pt, 8 / zoom) !== undefined;
    if (hit !== hoverMove) setHoverMove(hit);
  };

  const handleStartCropMove = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const activeCrop = draftCrop ?? cropBox;
    if (!activeCrop) return;
    e.stopPropagation();
    const pt = toCanvasCoords(e);
    cropDragRef.current = {
      kind: "move",
      startX: pt.x,
      startY: pt.y,
      initial: { ...activeCrop },
    };
    setDraftCrop({ ...activeCrop });
    setIsDrawing(true);
  };

  const handleStartCropResize = (handle: CropHandle, e: React.MouseEvent) => {
    if (e.button !== 0) return;
    const activeCrop = draftCrop ?? cropBox;
    if (!activeCrop) return;
    e.stopPropagation();
    cropDragRef.current = {
      kind: "resize",
      handle,
      initial: { ...activeCrop },
    };
    setDraftCrop({ ...activeCrop });
    setIsDrawing(true);
  };

  /** Puts the typed text on the picture and closes the box. True if the picture changed. */
  const handleCommitText = (): boolean => {
    if (!textModal) return false;
    const text = textModal.value.replace(/\s+$/, "");
    const { id, x, y } = textModal;
    setTextModal(null);
    lastEditRef.current.key = "";
    if (id) {
      const old = annotations.find((a) => a.id === id);
      if (!old || old.text === text) return false;
      onAnnotationsChange(
        text.trim()
          ? annotations.map((a) => (a.id === id ? fitText({ ...a, text }) : a))
          : annotations.filter((a) => a.id !== id),
        true
      );
      return true;
    }
    if (!text.trim()) return false;
    const item = fitText({
      id: newAnnotationId(),
      tool: "text",
      x1: x,
      y1: y - style.fontSize * 0.6,
      x2: x,
      y2: y,
      color: style.color,
      strokeWidth: style.strokeWidth,
      text,
      fontFamily: style.fontFamily,
      fontSize: style.fontSize,
      bold: style.bold,
      textStyle: style.textStyle,
    });
    onAnnotationsChange([...annotations, item], true);
    onToolChange("select");
    setSelectedId(item.id);
    return true;
  };

  useEffect(() => {
    commitTextRef.current = textModal ? handleCommitText : null;
    return () => {
      commitTextRef.current = null;
    };
  });

  const handleFitZoom = useCallback(() => {
    const img = imageRef.current;
    const stage = stageRef.current;
    if (!img || !stage) {
      setZoom(1);
      return;
    }
    setZoom(zoomToFit(stage, img));
  }, []);

  const displayW = Math.round(capture.width * zoom);
  const displayH = Math.round(capture.height * zoom);
  const activeCrop = draftCrop ?? cropBox;
  const hasVisibleCrop = isUsableCrop(activeCrop);

  const canvasCursorClass =
    activeTool === "select" && !pickingColor
      ? editDrag
        ? "cursor-grabbing"
        : hoverMove
          ? "cursor-move"
          : "cursor-default"
      : "cursor-crosshair";

  return (
    <div data-testid="annotation-editor" className="flex-1 flex flex-col min-h-0 bg-[#08080A]">
      <div
        ref={stageRef}
        className="relative flex-1 min-h-0 stage-checkerboard overflow-auto flex items-center justify-center p-12"
      >
        <ToolRail
          activeTool={activeTool}
          canUndo={canUndo}
          canRedo={canRedo}
          onToolChange={onToolChange}
          onUndo={onUndo}
          onRedo={onRedo}
        />

        <div
          data-testid="contextual-tool-pill"
          className="fixed top-11 left-1/2 -translate-x-1/2 z-20 h-10 px-3 rounded-full bg-[#121215]/95 backdrop-blur-md border border-[#27272A] shadow-xl flex items-center gap-3"
        >
          {pickingColor ? (
            <div data-testid="picking-color" className="flex items-center gap-2 text-[11px] text-[#9498A0]">
              <span
                className="w-4 h-4 rounded-full border border-[#383842]"
                style={{ backgroundColor: colorUnderMouse ?? "transparent" }}
              />
              <span>Click a color in the screenshot · Esc cancels</span>
            </div>
          ) : (
            <ToolOptions
              tool={activeTool}
              selected={selected}
              style={shownStyle}
              hasAnnotations={annotations.length > 0}
              onChange={changeStyle}
              onPickFromImage={() => {
                setColorUnderMouse(null);
                setPickingColor(true);
              }}
              onEditText={() => selected && openText(selected)}
              onDelete={deleteSelected}
              onClearAll={clearAll}
            />
          )}

          {activeTool === "crop" && (
            <div className="flex items-center gap-2">
              <span data-testid="crop-dimensions-label" className="text-[11px] text-[#9498A0] font-mono tabular-nums">
                {hasVisibleCrop && activeCrop
                  ? `${Math.round(activeCrop.width)} × ${Math.round(activeCrop.height)} px`
                  : "Drag on canvas to crop · Enter applies"}
              </span>
              {hasVisibleCrop && activeCrop && (
                <>
                  <button
                    type="button"
                    data-testid="btn-crop-apply-top"
                    onClick={() => onApplyCrop(activeCrop)}
                    className="h-6 px-2.5 rounded-full bg-[#E2E8F0] text-[#0B0B0D] text-[11px] font-semibold hover:bg-white transition-colors"
                  >
                    Apply Crop
                  </button>
                  <button
                    type="button"
                    data-testid="btn-crop-reset-top"
                    onClick={() => {
                      setDraftCrop(null);
                      onCropBoxChange(null);
                    }}
                    className="h-6 px-2 rounded-full text-[11px] text-[#9498A0] hover:text-[#F2F3F5] hover:bg-[#1E1E25]"
                  >
                    Reset
                  </button>
                </>
              )}
            </div>
          )}

        </div>

        <div
          data-testid="editor-frame-stage"
          className="transition-all"
          style={
            frameConfig.enabled
              ? {
                  padding: Math.round(FRAME_PADDING_PX[frameConfig.padding] * zoom),
                  background:
                    STUDIO_BACKDROPS.find((b) => b.id === frameConfig.backdrop)?.cssBackground ??
                    "#141418",
                  borderRadius: 12,
                  boxShadow: "0 20px 60px rgba(0,0,0,0.6)",
                  border: "1px solid #27272F",
                }
              : undefined
          }
        >
          <div
            className="relative"
            style={{
              width: displayW,
              height: displayH,
              borderRadius: frameConfig.enabled ? Math.round(frameConfig.radius * zoom) : 2,
              boxShadow: frameConfig.enabled
                ? frameConfig.shadow
                  ? "0 20px 48px rgba(0,0,0,0.65)"
                  : "none"
                : "0 24px 80px rgba(0,0,0,0.75)",
              outline: frameConfig.enabled
                ? "1px solid rgba(255,255,255,0.12)"
                : "1px solid #27272A",
            }}
          >
            <div
              className="w-full h-full overflow-hidden"
              style={{
                borderRadius: frameConfig.enabled ? Math.round(frameConfig.radius * zoom) : 2,
              }}
            >
              <canvas
                ref={canvasRef}
                data-testid="editor-canvas"
                onMouseDown={handleMouseDown}
                onMouseMove={handleCanvasHover}
                onDoubleClick={(e) => {
                  if (activeTool !== "select" || pickingColor) return;
                  const hit = pickAnnotation(annotations, toCanvasCoords(e), 8 / zoom);
                  if (hit?.tool === "text") openText(hit);
                }}
                className={`block w-full h-full ${canvasCursorClass}`}
              />
            </div>

            {selected && !pickingColor && (
              <SelectionOverlay
                item={selected}
                zoom={zoom}
                onStartResize={(handle, e) => startEditDrag(selected, handle, toCanvasCoords(e))}
              />
            )}

            {activeTool === "crop" && hasVisibleCrop && activeCrop && (
              <CropOverlay
                crop={activeCrop}
                zoom={zoom}
                stageWidth={displayW}
                stageHeight={displayH}
                showButtons={!isDrawing}
                onStartMove={handleStartCropMove}
                onStartResize={handleStartCropResize}
                onApply={() => onApplyCrop(activeCrop)}
                onCancel={() => {
                  setDraftCrop(null);
                  onCropBoxChange(null);
                }}
              />
            )}
          </div>
        </div>

        {textModal && (
          <TextDialog
            editing={textModal.id !== undefined}
            value={textModal.value}
            fontFamily={shownStyle.fontFamily}
            bold={shownStyle.bold}
            onChange={(value) => setTextModal({ ...textModal, value })}
            onCancel={() => setTextModal(null)}
            onDone={handleCommitText}
          />
        )}
      </div>

      <EditorFooter
        capture={capture}
        zoom={zoom}
        frameConfig={frameConfig}
        pinned={pinned}
        copiedFlash={copiedFlash}
        canClear={annotations.length > 0}
        onZoomChange={setZoom}
        onFitZoom={handleFitZoom}
        onRotate={onRotate90}
        onClearAll={clearAll}
        onFrameConfigChange={onFrameConfigChange}
        onNewCapture={onNewCapture}
        onOpenFilePicker={onOpenFilePicker}
        onTogglePin={onTogglePin}
        onDelete={onDeleteCapture}
        onSave={onSave}
        onCopy={onCopy}
      />
    </div>
  );
}
