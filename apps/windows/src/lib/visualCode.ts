/// Multi-frame visual pairing code mirrored from the Swift encoder.
///
/// Eight 15 by 15 grids carry a pairing link. Corners hold three solid 3 by 3
/// registration markers and the frame index. The remaining 189 cells carry a
/// 23-byte Reed-Solomon block (13 data + 10 parity, correcting five byte
/// errors). Each 13-byte data block is [frame index][12 link-stream bytes],
/// and the stream is [length][UTF-8 link][CRC-32] padded with zeros. Keep this
/// in sync with `apple/Sources/MeshlinkKit/VisualCode.swift`.

export const VISUAL_SIDE = 15;
export const VISUAL_FRAME_COUNT = 8;
export const VISUAL_FRAME_RATE = 12;
export const VISUAL_MAX_LINK = 91;

const PAYLOAD_BYTES = 12;
const CODE_BITS = 184;

const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
{
  let value = 1;
  for (let index = 0; index < 255; index += 1) {
    EXP[index] = value;
    value <<= 1;
    if (value & 0x100) value ^= 0x11d;
  }
  for (let index = 255; index < 512; index += 1) EXP[index] = EXP[index - 255]!;
  for (let index = 0; index < 255; index += 1) LOG[EXP[index]!] = index;
}

function gfMul(left: number, right: number): number {
  if (left === 0 || right === 0) return 0;
  return EXP[LOG[left]! + LOG[right]!]!;
}

const GENERATOR: number[] = (() => {
  let coefficients = [1];
  for (let index = 0; index < 10; index += 1) {
    const root = EXP[index]!;
    const next = new Array<number>(coefficients.length + 1).fill(0);
    for (let position = 0; position < coefficients.length; position += 1) {
      next[position]! ^= coefficients[position]!;
      next[position + 1]! ^= gfMul(coefficients[position]!, root);
    }
    coefficients = next;
  }
  return coefficients;
})();

function rsEncode(data: number[]): number[] {
  const work = new Uint8Array(23);
  work.set(data, 0);
  for (let index = 0; index < 13; index += 1) {
    const coefficient = work[index]!;
    if (coefficient === 0) continue;
    for (let term = 0; term <= 10; term += 1) {
      work[index + term]! ^= gfMul(GENERATOR[term]!, coefficient);
    }
  }
  return [...data, ...Array.from(work.slice(13, 23))];
}

function crc32(bytes: number[]): number {
  let crc = 0xffffffff;
  for (const byte of bytes) {
    crc ^= byte & 0xff;
    for (let bit = 0; bit < 8; bit += 1) {
      crc = (crc & 1) !== 0 ? ((crc >>> 1) ^ 0xedb88320) >>> 0 : crc >>> 1;
    }
  }
  return (~crc) >>> 0;
}

function isCorner(row: number, column: number): boolean {
  const top = row < 3;
  const bottom = row >= VISUAL_SIDE - 3;
  const left = column < 3;
  const right = column >= VISUAL_SIDE - 3;
  return (top && left) || (top && right) || (bottom && left) || (bottom && right);
}

function grid(index: number, payload: number[]): Uint8Array {
  const codeword = rsEncode([index, ...payload]);
  const bits = new Uint8Array(225);
  let cursor = 0;
  for (let row = 0; row < VISUAL_SIDE; row += 1) {
    for (let column = 0; column < VISUAL_SIDE; column += 1) {
      if (isCorner(row, column)) continue;
      if (cursor < CODE_BITS) {
        const byte = codeword[cursor >> 3] ?? 0;
        bits[row * VISUAL_SIDE + column] = (byte >> (7 - (cursor & 7))) & 1;
      }
      cursor += 1;
    }
  }
  for (let row = 0; row < 3; row += 1) {
    for (let column = 0; column < 3; column += 1) {
      bits[row * VISUAL_SIDE + column] = 1;
      bits[row * VISUAL_SIDE + (VISUAL_SIDE - 3 + column)] = 1;
      bits[(VISUAL_SIDE - 3 + row) * VISUAL_SIDE + column] = 1;
    }
  }
  for (let row = 0; row < 3; row += 1) {
    for (let column = 0; column < 3; column += 1) {
      bits[(VISUAL_SIDE - 3 + row) * VISUAL_SIDE + (VISUAL_SIDE - 3 + column)] =
        row === 0 && (index & (1 << column)) !== 0 ? 1 : 0;
    }
  }
  return bits;
}

export function visualFrames(link: string): Uint8Array[] | null {
  const linkBytes = Array.from(new TextEncoder().encode(link));
  if (linkBytes.length === 0 || linkBytes.length > VISUAL_MAX_LINK) return null;
  const crc = crc32(linkBytes);
  const stream = [
    linkBytes.length,
    ...linkBytes,
    (crc >>> 24) & 0xff,
    (crc >>> 16) & 0xff,
    (crc >>> 8) & 0xff,
    crc & 0xff,
  ];
  const capacity = PAYLOAD_BYTES * VISUAL_FRAME_COUNT;
  while (stream.length < capacity) stream.push(0);
  const frames: Uint8Array[] = [];
  for (let index = 0; index < VISUAL_FRAME_COUNT; index += 1) {
    const payload = stream.slice(index * PAYLOAD_BYTES, (index + 1) * PAYLOAD_BYTES);
    frames.push(grid(index, payload));
  }
  return frames;
}
