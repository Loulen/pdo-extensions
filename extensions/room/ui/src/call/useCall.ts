import { useSyncExternalStore } from "react";
import type { CallState, RoomCall } from "./call";

export const useCall = (call: RoomCall): CallState => useSyncExternalStore(call.subscribe, call.get);
