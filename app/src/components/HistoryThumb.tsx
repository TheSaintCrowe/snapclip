import { useEffect, useRef, useState } from "react";
import { Film, ImageOff } from "lucide-react";
import { loadHistoryThumbnail } from "../api/bridge";
import type { HistoryItem } from "../types/snapclip";

const THUMB_CACHE_LIMIT = 240;
const thumbCache = new Map<string, string>();
const inflight = new Map<string, Promise<string>>();

function cachePut(id: string, url: string) {
  if (thumbCache.size >= THUMB_CACHE_LIMIT) {
    const oldest = thumbCache.keys().next().value;
    if (oldest !== undefined) thumbCache.delete(oldest);
  }
  thumbCache.set(id, url);
}

export function evictHistoryThumbnail(id: string) {
  thumbCache.delete(id);
  inflight.delete(id);
}

function fetchThumb(id: string, maxPx: number): Promise<string> {
  const cached = thumbCache.get(id);
  if (cached) return Promise.resolve(cached);
  const pending = inflight.get(id);
  if (pending) return pending;
  const p = loadHistoryThumbnail(id, maxPx)
    .then((url) => {
      if (!url || !url.startsWith("data:image/")) throw new Error("Empty thumbnail");
      cachePut(id, url);
      return url;
    })
    .finally(() => {
      inflight.delete(id);
    });
  inflight.set(id, p);
  return p;
}

interface HistoryThumbProps {
  item: HistoryItem;
  maxPx?: number;
  className?: string;
  imgClassName?: string;
}

export function HistoryThumb({
  item,
  maxPx = 200,
  className = "",
  imgClassName = "w-full h-full object-cover",
}: HistoryThumbProps) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const [url, setUrl] = useState<string | null>(() => thumbCache.get(item.id) ?? null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    setFailed(false);
    const cached = thumbCache.get(item.id);
    if (cached) {
      setUrl(cached);
      return;
    }
    setUrl(null);
    const start = () => {
      fetchThumb(item.id, maxPx)
        .then((u) => {
          if (!cancelled) setUrl(u);
        })
        .catch(() => {
          if (!cancelled) setFailed(true);
        });
    };
    const host = hostRef.current;
    let observer: IntersectionObserver | null = null;
    if (host && typeof IntersectionObserver !== "undefined") {
      observer = new IntersectionObserver(
        (entries) => {
          if (entries.some((e) => e.isIntersecting)) {
            observer?.disconnect();
            observer = null;
            start();
          }
        },
        { rootMargin: "120px" }
      );
      observer.observe(host);
    } else {
      start();
    }
    return () => {
      cancelled = true;
      observer?.disconnect();
    };
  }, [item.id, maxPx]);

  return (
    <div
      ref={hostRef}
      data-testid="history-thumb"
      data-thumb-state={url ? "loaded" : failed ? "missing" : "loading"}
      className={"w-full h-full flex items-center justify-center " + className}
    >
      {url ? (
        <img
          src={url}
          alt={item.filename}
          draggable={false}
          decoding="async"
          className={imgClassName}
          onError={() => {
            evictHistoryThumbnail(item.id);
            setUrl(null);
            setFailed(true);
          }}
        />
      ) : failed ? (
        <ImageOff className="w-4 h-4 text-[#55585F]" aria-label="Preview unavailable" />
      ) : (
        <Film className="w-4 h-4 text-[#4A4D55]" />
      )}
    </div>
  );
}
