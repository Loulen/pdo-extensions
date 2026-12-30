import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** The classes joined, the last one winning over a conflicting Tailwind class. */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
