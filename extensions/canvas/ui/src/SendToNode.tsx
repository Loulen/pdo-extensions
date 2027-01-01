// « Send to node… » once asked (CAN-8): the image of the selection made by the
// board, the nodes it may go to read from the daemon, the list
// (SendPicker.tsx); a send lays how to read the image in the node's prompt, not
// submitted, then a toast offers « Go to node ». Outside Excalidraw: the board
// gives the image.
import { useEffect, useState } from "react";
import { toast } from "@pdo/extension-ui";
import type { Api, SendTarget } from "./api";
import SendPicker from "./SendPicker";
import { sentText } from "./send";

/** A selection to send: how many elements, and its image (a PNG) on the way. */
export interface Selection {
  count: number;
  image: Promise<Blob>;
}

/** What the daemon names the file after. */
const FILE_NAME = "selection";

export default function SendToNode({
  api,
  canvasId,
  selection,
  onGoTo,
  onClose,
}: {
  api: Api;
  canvasId: string;
  selection: Selection;
  /** « Go to node »: its Canvas open, the node centred, its terminal focused. */
  onGoTo: (target: SendTarget) => void;
  onClose: () => void;
}) {
  const [targets, setTargets] = useState<SendTarget[] | null>(null);
  const [image, setImage] = useState<{ blob: Blob; url: string } | null>(null);

  useEffect(() => {
    let live = true;
    api.sendTargets().then(
      (list) => live && setTargets(list),
      (e: unknown) => {
        if (!live) return;
        toast(`The agent nodes could not load: ${e instanceof Error ? e.message : String(e)}`, "error");
        setTargets([]);
      },
    );
    return () => {
      live = false;
    };
  }, [api]);

  useEffect(() => {
    let live = true;
    let url: string | null = null;
    selection.image.then(
      (blob) => {
        if (!live) return;
        url = URL.createObjectURL(blob);
        setImage({ blob, url });
      },
      (e: unknown) => {
        if (!live) return;
        toast(`The image of the selection could not be made: ${e instanceof Error ? e.message : String(e)}`, "error");
        onClose();
      },
    );
    return () => {
      live = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [selection, onClose]);

  const send = async (target: SendTarget) => {
    if (!image) return;
    await api.sendToNode(target.id, image.blob, FILE_NAME);
    toast(sentText(target.name), "success", { actionLabel: "Go to node", onAction: () => onGoTo(target) });
    onClose();
  };

  return (
    <SendPicker
      canvasId={canvasId}
      targets={targets}
      preview={image?.url ?? null}
      count={selection.count}
      onSend={send}
      onClose={onClose}
    />
  );
}
