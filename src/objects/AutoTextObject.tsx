import React, { useLayoutEffect, useRef, useState } from "react";
import { ObjectaItem } from "../types/objecta";

interface AutoTextObjectProps {
  item: ObjectaItem;
  isEditable: boolean;
  viewportKey: string;
  onChange: (value: string) => void;
  onAutoSize: (width: number, height: number) => void;
  onRenderStatus: (status: TextRenderStatus) => void;
}

export interface TextRenderStatus {
  id: string;
  displayedText: string;
  visible: boolean;
  width: number;
  height: number;
  color: string;
  opacity: number;
  fontFamily: string;
  fontReady: boolean;
}

const FALLBACK_FONT = "Arial, 'Segoe UI', sans-serif";
const LINE_HEIGHT = 1.35;
const VERTICAL_PADDING = 4;

export const AutoTextObject: React.FC<AutoTextObjectProps> = ({
  item,
  isEditable,
  viewportKey,
  onChange,
  onAutoSize,
  onRenderStatus,
}) => {
  const textRef = useRef<HTMLTextAreaElement | null>(null);
  const [measurementReady, setMeasurementReady] = useState(false);
  const sizeHandlerRef = useRef(onAutoSize);
  const statusHandlerRef = useRef(onRenderStatus);

  sizeHandlerRef.current = onAutoSize;
  statusHandlerRef.current = onRenderStatus;

  useLayoutEffect(() => {
    let cancelled = false;
    const measure = async () => {
      setMeasurementReady(false);
      if (document.fonts?.ready) await document.fonts.ready;
      if (cancelled) return;

      const element = textRef.current;
      if (!element) return;
      element.style.height = "0px";
      const style = window.getComputedStyle(element);
      const fontSize = Number.parseFloat(style.fontSize) || 14;
      const lineHeight =
        Number.parseFloat(style.lineHeight) || fontSize * LINE_HEIGHT;
      const measuredContentHeight = Math.max(
        element.scrollHeight,
        element.clientHeight,
        lineHeight + VERTICAL_PADDING,
      );
      const desiredHeight = Math.ceil(measuredContentHeight);
      element.style.height = `${desiredHeight}px`;
      setMeasurementReady(true);

      const currentItemHeight = Math.ceil(item.height);
      if (
        item.content.trim() &&
        (Math.abs(currentItemHeight - desiredHeight) > 1 || item.width < 120)
      ) {
        sizeHandlerRef.current(Math.max(item.width, 120), desiredHeight);
      }

      const computed = window.getComputedStyle(element);
      const colorIsVisible =
        computed.color !== "rgba(0, 0, 0, 0)" &&
        computed.visibility !== "hidden" &&
        computed.display !== "none";
      const opacity = Number.parseFloat(computed.opacity) || 0;
      const bounds = element.getBoundingClientRect();
      const intersectsViewport =
        bounds.right > 0 &&
        bounds.bottom > 0 &&
        bounds.left < window.innerWidth &&
        bounds.top < window.innerHeight;
      statusHandlerRef.current({
        id: item.id,
        displayedText: element.value,
        visible:
          element.clientWidth > 0 &&
          element.clientHeight > 0 &&
          colorIsVisible &&
          opacity === 1 &&
          intersectsViewport &&
          item.content.trim().length > 0,
        width: element.clientWidth,
        height: element.clientHeight,
        color: computed.color,
        opacity,
        fontFamily: computed.fontFamily,
        fontReady: !document.fonts || document.fonts.status === "loaded",
      });
    };

    void measure();
    return () => {
      cancelled = true;
    };
  }, [
    item.id,
    item.content,
    item.width,
    item.height,
    item.x,
    item.y,
    viewportKey,
  ]);

  return (
    <textarea
      ref={textRef}
      value={item.content}
      onChange={(event) => onChange(event.target.value)}
      placeholder="Écrivez ici..."
      readOnly={!isEditable}
      spellCheck={false}
      style={{
        display: "block",
        width: "100%",
        minHeight: 20,
        height: Math.max(item.height, 20),
        overflow: measurementReady ? "hidden" : "visible",
        resize: "none",
        padding: `${VERTICAL_PADDING / 2}px 0`,
        margin: 0,
        border: "none",
        outline: "none",
        boxSizing: "border-box",
        whiteSpace: "pre-wrap",
        overflowWrap: "anywhere",
        fontFamily: FALLBACK_FONT,
        fontSize: 14,
        lineHeight: LINE_HEIGHT,
        color: "#111827",
        background: "transparent",
        opacity: 1,
        cursor: isEditable ? "text" : "default",
      }}
    />
  );
};
