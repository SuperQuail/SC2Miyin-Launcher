import { useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";

import { MIYIN } from "../../api/art";
import { api } from "../../api/bridge";
import { errorText } from "../../api/errors";
import type { Notify } from "../state/useNotify";
import { version } from "../../../package.json";
import { parseStartupAnnouncements, type AnnouncementSpan, type StartupAnnouncement } from "./announcements";
import config from "./startup-announcements.json";
import { recordShown, startupQueue } from "./startupQueue";
import "./startup-announcements.css";

const announcements = parseStartupAnnouncements(config);

export function StartupAnnouncements({ paused, notify, children }: {
  paused: boolean;
  notify: Notify;
  children?: ReactNode;
}) {
  const [queue, setQueue] = useState(() => startupQueue(announcements, version));
  const announcement = queue[0];
  if (!announcement) return children;
  if (paused) return null;
  return (
    <AnnouncementDialog
      key={announcement.id}
      announcement={announcement}
      notify={notify}
      onClose={() => {
        recordShown(announcement);
        setQueue((current) => current[0] === announcement ? current.slice(1) : current);
      }}
    />
  );
}

export function AnnouncementDialog({ announcement, notify, onClose }: {
  announcement: StartupAnnouncement;
  notify: Notify;
  onClose: () => void;
}) {
  const heading = useId();
  const dialog = useRef<HTMLDialogElement>(null);
  const close = useRef<HTMLButtonElement>(null);

  useLayoutEffect(() => {
    const element = dialog.current;
    if (!element) return;
    element.showModal();
    close.current?.focus();
    return () => element.close();
  }, [announcement]);

  return (
    <dialog
      className="sheet__card startup-announcement"
      ref={dialog}
      aria-labelledby={heading}
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
    >
      <header className="startup-announcement__head">
        <img src={MIYIN.chibi} width="52" height="52" alt="" />
        <h2 className="sheet__title" id={heading} style={{ color: announcement.titleColor }}>{announcement.title}</h2>
        <button
          className="btn btn-text startup-announcement__close"
          ref={close}
          type="button"
          aria-label="关闭公告"
          title="关闭公告"
          style={{ color: announcement.closeColor }}
          onClick={onClose}
        >
          <span aria-hidden="true">✕</span>
        </button>
      </header>
      <div className="sheet__body startup-announcement__body">
        {announcement.blocks.map((block, index) => {
          if (block.type === "list") {
            const List = block.ordered ? "ol" : "ul";
            return (
              <List key={index}>
                {block.items.map((spans, item) => <li key={item}><Spans spans={spans} notify={notify} /></li>)}
              </List>
            );
          }
          const Block = block.type === "heading" ? "h3" : "p";
          return <Block key={index} className={block.align === "end" ? "startup-announcement__signature" : undefined}><Spans spans={block.spans} notify={notify} /></Block>;
        })}
      </div>
      <footer className="startup-announcement__foot">
        <button type="button" className="btn btn-primary" onClick={onClose}>我知道了</button>
      </footer>
    </dialog>
  );
}

function Spans({ spans, notify }: { spans: AnnouncementSpan[]; notify: Notify }) {
  return spans.map(({ text, color, backgroundColor, bold, italic, underline, href }, index) => {
    const style = { color, backgroundColor };
    let content = <>{text}</>;
    if (bold) content = <strong>{content}</strong>;
    if (italic) content = <em>{content}</em>;
    if (underline) content = <u>{content}</u>;
    return href ? (
      <a
        key={index}
        href={href}
        style={style}
        onClick={(event) => {
          event.preventDefault();
          void api.openUrl(href).catch((error) => notify("error", errorText(error)));
        }}
        onAuxClick={(event) => event.preventDefault()}
      >
        {content}
      </a>
    ) : <span key={index} style={style}>{content}</span>;
  });
}
