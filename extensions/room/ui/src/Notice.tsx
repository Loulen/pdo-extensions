// What the centre says when it has nothing else to show: an icon, a title, a
// sentence, then what goes with them.
import type { ReactNode } from "react";
import type { Icon } from "@pdo/extension-ui";

export default function Notice({
  icon: NoticeIcon,
  title,
  text,
  children,
}: {
  icon: Icon;
  title: string;
  text?: string;
  children?: ReactNode;
}) {
  return (
    <div className="flex min-h-0 flex-1 flex-col items-center gap-3 overflow-y-auto px-6 py-6 text-center text-md">
      <NoticeIcon size={28} className="mt-auto shrink-0 text-text-3" aria-hidden />
      <h2 className="text-md text-text-2">{title}</h2>
      {text && <p className="max-w-md text-text-3">{text}</p>}
      {children}
      <div className="mb-auto" />
    </div>
  );
}
