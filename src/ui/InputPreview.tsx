import type { CSSProperties } from "react";
import { Icon, displayHotkey } from "./Controls";

type Props = {
  hint: string;
  hotkey: string;
  opacity: number;
  volume: number;
};

// 用固定的示意波形呈现相对音量。每侧共用一条路径，调整滑块只需缩放，不采集音频。
const peaks = [
  2, 4, 7, 3, 6, 12, 8, 4, 10, 15, 7, 4, 3, 6, 11, 5, 8, 13, 20, 14, 23, 9, 5, 12,
  7, 3, 4, 10, 6, 15, 25, 17, 32, 24, 12, 18, 9, 4, 7, 5, 12, 16, 8, 6, 9, 3, 2,
];
const waveform = peaks.map((peak, i) => `M${i * 5 + 2} ${36 - peak}v${peak * 2}`).join("");

export default function InputPreview({ hint, hotkey, opacity, volume }: Props) {
  // 和原生输入框一样，透明度只作用在背景层，图标和文字保持清晰。
  const style = { "--backdrop-opacity": opacity, "--gain": volume } as CSSProperties;
  return (
    <figure className="input-preview" aria-label="输入框预览" style={style}>
      <div className="preview-stage">
        {["left", "right"].map((side) => (
          <svg key={side} className={`wave ${side}`} viewBox="0 0 235 72" preserveAspectRatio="none" aria-hidden="true">
            <path d={waveform} stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
          </svg>
        ))}
        <div className="preview-bar">
          <Icon name="wave" size={19} />
          <span className="min-w-0 flex-1 truncate whitespace-pre">{hint}</span>
          <span className="preview-play"><Icon name="play" size={26} /></span>
          <span className="preview-gear"><Icon name="settings" size={22} /></span>
        </div>
      </div>
      <figcaption>
        <span>输入框预览</span>
        {hotkey && <span><kbd>{displayHotkey(hotkey)}</kbd> 唤起</span>}
        <span><kbd>Enter</kbd> 朗读</span>
        <span><kbd>Esc</kbd> 收起</span>
      </figcaption>
    </figure>
  );
}
