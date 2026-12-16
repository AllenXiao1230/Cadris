import { memo, useMemo, type MouseEvent, type RefObject, type UIEvent } from "react";
import { GRID_GAP, GRID_PADDING, labels, colorLabels } from "../../lib/constants";
import { Icon } from "../common/Icon";
import { optionId, photoFormats, ratingLabel } from "../../lib/format";
import type {
  AssistanceResult,
  BurstInfo,
  GalleryItem,
  GalleryRow,
  GridMode,
  LibraryItem,
  PreviewProfile,
} from "../../types/photo";
import { CachedPhotoImage } from "../common/CachedPhotoImage";
type GalleryViewProps = {
  root: string;
  gridMode: GridMode;
  previewProfile: PreviewProfile;
  rawCacheOnly: boolean;
  libraryItems: LibraryItem[];
  gridViewportRef: RefObject<HTMLElement | null>;
  gridBounds: { width: number; height: number };
  rowCount: number;
  cardHeight: number;
  firstRow: number;
  columnCount: number;
  virtualStart: number;
  virtualItems: LibraryItem[];
  galleryHeight: number;
  galleryRows: GalleryRow[];
  firstGalleryRow: number;
  lastGalleryRow: number;
  burstByPhoto: Map<string, BurstInfo>;
  burstBestFrames: Map<string, string>;
  assistanceByPath: Map<string, AssistanceResult>;
  selectedPaths: Set<string>;
  comparison: string[];
  active: number;
  onFocusPhoto: (index: number) => void;
  onSelectPhoto: (index: number, event: MouseEvent<HTMLButtonElement>) => void;
  onOpenLoupe: () => void;
  onExpandBurst?: (groupId: string) => void;
  onScroll: (event: UIEvent<HTMLElement>) => void;
  onRememberRatio: (relativePath: string, image: HTMLImageElement) => void;
};

type CardProps = {
  root: string;
  previewProfile: PreviewProfile;
  rawCacheOnly: boolean;
  item: LibraryItem;
  index: number;
  burst?: BurstInfo;
  isBurstBest: boolean;
  assistance?: AssistanceResult;
  isSelected: boolean;
  isCompared: boolean;
  isActive: boolean;
  square: boolean;
  width?: number;
  onFocusPhoto: (index: number) => void;
  onSelectPhoto: (index: number, event: MouseEvent<HTMLButtonElement>) => void;
  onOpenLoupe: () => void;
  onExpandBurst?: (groupId: string) => void;
  onRememberRatio: (relativePath: string, image: HTMLImageElement) => void;
};

const Card = memo(function Card({
  root,
  previewProfile,
  rawCacheOnly,
  item,
  index,
  burst,
  isBurstBest,
  assistance,
  isSelected,
  isCompared,
  isActive,
  square,
  width,
  onFocusPhoto,
  onSelectPhoto,
  onOpenLoupe,
  onExpandBurst,
  onRememberRatio,
}: CardProps) {
  const photo = item.primary;
  const className = `${square ? "card square-card" : "photo-card"} ${photo.decision}${isActive ? " selected" : ""}${isSelected ? " multi-selected" : ""}${isCompared ? " compare-selected" : ""}${item.stackCount ? " burst-stacked" : ""}`;
  const format = photoFormats(item.photos);
  const stackId = item.stackGroupId;
  const isVisualStack = item.stackKind === "visual";
  const burstText = item.stackCount
    ? `${isVisualStack ? "場景" : "連拍"} ×${item.stackCount}`
    : burst ? `連拍 ${burst.position + 1}/${burst.total}` : "";
  const best = isBurstBest ? "最佳" : assistance?.recommendedBest ? "AI 最佳" : "";
  const warning = [assistance?.blurHint && "模糊", assistance?.blinkHint && "閉眼"].filter(Boolean).join("、");
  const label = [
    photo.name, labels[photo.decision], ratingLabel(photo.rating),
    item.kind === "pair" ? `${format} 配對，${item.photos.length} 個檔案` : format,
    burstText, best, assistance?.qualityScore != null && `AI 品質 ${assistance.qualityScore} 分`,
    warning && `疑似${warning}`, photo.colorLabel && photo.colorLabel !== "none" && colorLabels[photo.colorLabel],
    isSelected && "已選取", isCompared && "已加入比較", isActive && "目前照片",
  ].filter(Boolean).join("，");

  return (
    <div className={className} style={width ? { flexBasis: width } : undefined}>
      <button
        className="photo-hit"
        type="button"
        id={optionId(photo.relativePath)}
        role="option"
        tabIndex={isActive ? 0 : -1}
        aria-label={label}
        title={label}
        aria-selected={isSelected}
        onFocus={() => onFocusPhoto(index)}
        onClick={(event) => onSelectPhoto(index, event)}
        onDoubleClick={onOpenLoupe}
      />
      <CachedPhotoImage
        root={root}
        photo={photo}
        variant="grid"
        previewProfile={previewProfile}
        rawCacheOnly={rawCacheOnly}
        alt=""
        loading="lazy"
        onLoad={(event) => onRememberRatio(photo.relativePath, event.currentTarget)}
      />
      <div className="photo-meta" aria-hidden="true">
        {photo.decision !== "unreviewed" && (
          <span className={`photo-flag ${photo.decision}`}>
            <Icon name={photo.decision === "keep" ? "check" : "close"} />
            <span>{labels[photo.decision]}</span>
          </span>
        )}
        {photo.rating > 0 && <span className="photo-rating"><Icon name="star" />{photo.rating}</span>}
        {photo.colorLabel && photo.colorLabel !== "none" && <span className={`color-label-dot ${photo.colorLabel}`} />}
        <span className={item.kind === "pair" ? "photo-format paired" : "photo-format"}>
          <span>{format}</span>
          {item.kind === "pair" && <b>+{item.photos.length - 1}</b>}
        </span>
      </div>
      <div className="photo-insights">
        {stackId && item.stackCount ? (
          <button type="button" className="stack-badge" onClick={() => onExpandBurst?.(stackId)}
            aria-label={`展開 ${item.stackCount} 張${isVisualStack ? "相似場景" : "連拍"}`}
            title={`展開${isVisualStack ? "視覺場景" : "連拍組"}（Enter）`}>
            {burstText}
          </button>
        ) : burstText && <span className="burst-badge">{burstText}</span>}
        {best && <span className="best-badge">{best}</span>}
        {warning && <span className="ai-blur-badge">{warning}</span>}
      </div>
    </div>
  );
});

function getCardState(
  item: LibraryItem,
  index: number,
  burstByPhoto: Map<string, BurstInfo>,
  burstBestFrames: Map<string, string>,
  assistanceByPath: Map<string, AssistanceResult>,
  selectedPaths: Set<string>,
  comparisonSet: Set<string>,
  active: number,
) {
  const photo = item.primary;
  const burst = burstByPhoto.get(photo.relativePath);
  const assistance = assistanceByPath.get(photo.relativePath);
  return {
    burst,
    isBurstBest: Boolean(burst && burstBestFrames.get(burst.group.id) === photo.relativePath),
    assistance,
    isSelected: item.photos.every((member) => selectedPaths.has(member.relativePath)),
    isCompared: comparisonSet.has(photo.relativePath),
    isActive: index === active,
  };
}

export function GalleryView(props: GalleryViewProps) {
  const comparisonSet = useMemo(() => new Set(props.comparison), [props.comparison]);
  const activeItem = props.libraryItems[props.active];
  const activeOptionId = activeItem ? optionId(activeItem.primary.relativePath) : undefined;
  const shared = {
    root: props.root,
    previewProfile: props.previewProfile,
    rawCacheOnly: props.rawCacheOnly,
    onFocusPhoto: props.onFocusPhoto,
    onSelectPhoto: props.onSelectPhoto,
    onOpenLoupe: props.onOpenLoupe,
    onExpandBurst: props.onExpandBurst,
    onRememberRatio: props.onRememberRatio,
  };

  if (props.gridMode === "square") {
    const rowStride = props.cardHeight + GRID_GAP;
    const contentHeight = props.rowCount > 0 ? props.rowCount * rowStride - GRID_GAP + GRID_PADDING * 2 : GRID_PADDING * 2;
    return (
      <section className="grid-viewport" ref={props.gridViewportRef} aria-label={`${props.libraryItems.length} 個圖庫項目的正方形圖庫`} onScroll={props.onScroll}>
        <div className="grid-spacer" style={{ height: Math.max(props.gridBounds.height, contentHeight) }}>
          <div
            className="grid square-grid"
            role="listbox"
            aria-label="照片選取清單"
            aria-multiselectable="true"
            aria-activedescendant={activeOptionId}
            style={{
              top: props.firstRow * rowStride + GRID_PADDING,
              left: GRID_PADDING,
              right: GRID_PADDING,
              gridTemplateColumns: `repeat(${props.columnCount}, minmax(0, 1fr))`,
              gridAutoRows: `${props.cardHeight}px`,
            }}
          >
            {props.virtualItems.map((item, offset) => {
              const index = props.virtualStart + offset;
              return (
                <Card
                  key={item.key}
                  item={item}
                  index={index}
                  square
                  {...shared}
                  {...getCardState(item, index, props.burstByPhoto, props.burstBestFrames, props.assistanceByPath, props.selectedPaths, comparisonSet, props.active)}
                />
              );
            })}
          </div>
        </div>
      </section>
    );
  }

  return (
    <section className="grid-viewport" ref={props.gridViewportRef} aria-label={`${props.libraryItems.length} 個圖庫項目的照片格點`} onScroll={props.onScroll}>
      <div className="photo-gallery-spacer" style={{ height: Math.max(props.gridBounds.height, props.galleryHeight) }}>
        <div
          className="photo-gallery"
          role="listbox"
          aria-label="照片選取清單"
          aria-multiselectable="true"
          aria-activedescendant={activeOptionId}
          style={{ top: props.galleryRows[props.firstGalleryRow]?.top ?? GRID_PADDING, left: GRID_PADDING, right: GRID_PADDING }}
        >
          {props.galleryRows.slice(props.firstGalleryRow, props.lastGalleryRow).map((row: GalleryRow, rowOffset) => (
            <div className="photo-row" key={row.items[0]?.item.key ?? props.firstGalleryRow + rowOffset} style={{ height: row.height }}>
              {row.items.map((entry: GalleryItem) => (
                <Card
                  key={entry.item.key}
                  item={entry.item}
                  index={entry.index}
                  width={entry.width}
                  square={false}
                  {...shared}
                  {...getCardState(entry.item, entry.index, props.burstByPhoto, props.burstBestFrames, props.assistanceByPath, props.selectedPaths, comparisonSet, props.active)}
                />
              ))}
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
