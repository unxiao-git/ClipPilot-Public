import { useEffect, useState } from "react";

import { getClipboardImageData } from "../services/clipboardApi";
import type { ClipboardItem } from "../types/clipboard";

interface ClipboardHistoryItemProps {
  item: ClipboardItem;
  onCopy: (id: number) => void;
  onDelete: (id: number) => void;
  onFavorite?: (item: ClipboardItem) => void;
  onSendToBlackboard?: (item: ClipboardItem) => void;
}

function stopItemAction(event: React.SyntheticEvent) {
  event.stopPropagation();
}

function copyItemFromPreview(event: React.KeyboardEvent, onCopy: () => void) {
  if (event.key === "Enter" || event.key === " ") {
    event.preventDefault();
    onCopy();
  }
}

export function ClipboardHistoryItem({ item, onCopy, onDelete, onFavorite, onSendToBlackboard }: ClipboardHistoryItemProps) {
  const [imageSrc, setImageSrc] = useState<string | null>(null);

  useEffect(() => {
    if (item.kind !== "image") {
      setImageSrc(null);
      return undefined;
    }

    let objectUrl: string | null = null;
    let isMounted = true;

    void getClipboardImageData(item.id)
      .then((bytes) => {
        if (!isMounted) {
          return;
        }

        objectUrl = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
        setImageSrc(objectUrl);
      })
      .catch(() => {
        if (isMounted) {
          setImageSrc(null);
        }
      });

    return () => {
      isMounted = false;

      if (objectUrl) {
        URL.revokeObjectURL(objectUrl);
      }
    };
  }, [item.id, item.kind]);

  return (
    <article className="history-item">
      <div className="history-item__meta">
        <span>{item.kind === "text" ? "文本" : "图片"}</span>
        <time>{new Date(item.createdAt).toLocaleString()}</time>
      </div>
      {item.kind === "text" ? (
        <p
          className="history-item__preview-action"
          role="button"
          tabIndex={0}
          title="点击复制这条历史"
          onClick={() => onCopy(item.id)}
          onKeyDown={(event) => copyItemFromPreview(event, () => onCopy(item.id))}
        >
          {item.preview}
        </p>
      ) : imageSrc ? (
        <figure
          className="image-preview history-item__preview-action"
          role="button"
          tabIndex={0}
          title="点击复制这张图片"
          onClick={() => onCopy(item.id)}
          onKeyDown={(event) => copyItemFromPreview(event, () => onCopy(item.id))}
        >
          <img alt={item.preview} src={imageSrc} />
          <figcaption>{item.preview}</figcaption>
        </figure>
      ) : (
        <div
          className="image-placeholder history-item__preview-action"
          role="button"
          tabIndex={0}
          title="点击复制这张图片"
          onClick={() => onCopy(item.id)}
          onKeyDown={(event) => copyItemFromPreview(event, () => onCopy(item.id))}
        >
          图片缩略图不可用
        </div>
      )}
      <div className="history-item__actions">
        {item.kind === "text" && onFavorite ? (
          <button
            type="button"
            onKeyDown={stopItemAction}
            onMouseDown={stopItemAction}
            onClick={(event) => {
              event.stopPropagation();
              onFavorite(item);
            }}
          >
            收藏
          </button>
        ) : null}
        {item.kind === "text" && onSendToBlackboard ? (
          <button
            type="button"
            onKeyDown={stopItemAction}
            onMouseDown={stopItemAction}
            onClick={(event) => {
              event.stopPropagation();
              onSendToBlackboard(item);
            }}
          >
            送到小黑板
          </button>
        ) : null}
        <button
          type="button"
          onKeyDown={stopItemAction}
          onMouseDown={stopItemAction}
          onClick={(event) => {
            event.stopPropagation();
            onDelete(item.id);
          }}
        >
          删除
        </button>
      </div>
    </article>
  );
}
