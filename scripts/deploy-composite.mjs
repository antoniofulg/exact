// Composite RFC 10073 `id-MLDSA65-Ed25519-SHA512` keygen, signing,
// and cohort key-kind checks for the publisher (LLP 1026 D11; #3024).
import { createHash, createPrivateKey, createPublicKey } from 'node:crypto';
import { closeSync, openSync, readFileSync, readSync } from 'node:fs';

/** A refusal: printed as one line, exit 1. Anything else is a bug and keeps its stack. */
export class Refusal extends Error {}
export const refuse = (message) => { throw new Refusal(message); };

export const COMPOSITE_ALGORITHM = 'MLDSA65-Ed25519-SHA512', COMPOSITE_KEY_PREFIX = `${COMPOSITE_ALGORITHM}:`, ED25519_ALGORITHM = 'ed25519';
export const ED25519_PUBLIC_KEY_BYTES = 32, ED25519_SIGNATURE_BYTES = 64, ML_DSA_65_PUBLIC_KEY_BYTES = 1952, ML_DSA_65_SIGNATURE_BYTES = 3309;
export const COMPOSITE_PUBLIC_KEY_BYTES = ML_DSA_65_PUBLIC_KEY_BYTES + ED25519_PUBLIC_KEY_BYTES;
export const COMPOSITE_SIGNATURE_BYTES = ML_DSA_65_SIGNATURE_BYTES + ED25519_SIGNATURE_BYTES;
export const UPDATE_HEAD_CONTEXT = Buffer.from('exact2 update head v1');
const COMPOSITE_PREFIX = Buffer.from('CompositeAlgorithmSignatures2025'), COMPOSITE_LABEL = Buffer.from('COMPSIG-MLDSA65-Ed25519-SHA512');
const ML_DSA_65_SPKI_PREFIX = Buffer.from('308207b2300b0609608648016503040312038207a100', 'hex'), ED25519_SPKI_PREFIX = Buffer.from('302a300506032b6570032100', 'hex');
const COMPOSITE_FILE_RULE = `a ${COMPOSITE_ALGORITHM} key file must hold two PKCS#8 blocks: ML-DSA-65 then Ed25519`, MAX_COMPOSITE_KEY_FILE_BYTES = 64 * 1024;
const PEM_BEGIN = /^-----BEGIN ((?:[A-Z0-9 ]* )?PRIVATE KEY)-----[ \t\r\v\f]*$/, PEM_END = /^-----END ((?:[A-Z0-9 ]* )?PRIVATE KEY)-----[ \t\r\v\f]*$/;
const STRAY_PRIVATE_BOUNDARY = /^-----(?:BEGIN|END) (?:[A-Z0-9 ]* )?PRIVATE KEY-----/;
if (COMPOSITE_PUBLIC_KEY_BYTES !== 1984 || COMPOSITE_SIGNATURE_BYTES !== 3373
  || COMPOSITE_PREFIX.length + COMPOSITE_LABEL.length + 1 + UPDATE_HEAD_CONTEXT.length + 64 !== 148) throw new Error('composite algorithm constants out of invariant');

export const parseAlgorithmFlag = (value) => (value === undefined ? COMPOSITE_ALGORITHM : (value === COMPOSITE_ALGORITHM || value === ED25519_ALGORITHM) ? value : refuse(`--algorithm ${value}: ${COMPOSITE_ALGORITHM} or ${ED25519_ALGORITHM}`));

export function keyKind(encoded, label) {
  if (typeof encoded !== 'string') refuse(`${label} is not a string`);
  if (encoded.startsWith(COMPOSITE_KEY_PREFIX)) return COMPOSITE_ALGORITHM;
  if (encoded.includes(':')) refuse(`${label} names unsupported algorithm ${JSON.stringify(encoded.slice(0, encoded.indexOf(':')))}`);
  return ED25519_ALGORITHM;
}

export function canonicalBase64(text, expectedBytes, label) {
  if (typeof text !== 'string') refuse(`${label} is not base64 text`);
  const decoded = Buffer.from(text, 'base64');
  if (decoded.length !== expectedBytes || decoded.toString('base64') !== text) refuse(`${label} is not canonical base64 of ${expectedBytes} bytes`);
  return decoded;
}

/** RFC 10073 §4 `M' = Prefix || Label || len(ctx) || ctx || SHA-512(M)`. */
export function buildCompositeMPrime(message, context = UPDATE_HEAD_CONTEXT) {
  const ctx = Buffer.isBuffer(context) ? context : Buffer.from(context);
  if (ctx.length > 255) refuse(`composite context is ${ctx.length} bytes; the most is 255`);
  const out = Buffer.concat([COMPOSITE_PREFIX, COMPOSITE_LABEL, Buffer.from([ctx.length]), ctx, createHash('sha512').update(message).digest()]);
  if (out.length !== 127 + ctx.length) throw new Error(`unexpected composite M' length ${out.length}`);
  return out;
}

/** Sign `message` under RFC 10073 `id-MLDSA65-Ed25519-SHA512` through `crypto.subtle`. */
export async function signComposite(mlDsaPrivateKey, ed25519PrivateKey, message, context = UPDATE_HEAD_CONTEXT) {
  const mPrime = buildCompositeMPrime(message, context);
  const pqSig = Buffer.from(await crypto.subtle.sign({ name: 'ML-DSA-65', context: COMPOSITE_LABEL }, mlDsaPrivateKey, mPrime));
  const edSig = Buffer.from(await crypto.subtle.sign('Ed25519', ed25519PrivateKey, mPrime));
  if (pqSig.length !== ML_DSA_65_SIGNATURE_BYTES || edSig.length !== ED25519_SIGNATURE_BYTES) throw new Error(`unexpected composite signature lengths (${pqSig.length}, ${edSig.length})`);
  return Buffer.concat([pqSig, edSig]);
}

const toPkcs8Pem = (der) => `-----BEGIN PRIVATE KEY-----\n${der.toString('base64').replace(/.{1,64}/g, '$&\n')}-----END PRIVATE KEY-----\n`;

/** Generate a composite keypair: two PKCS#8 PEM blocks (ML-DSA-65 seed then Ed25519)
 * and the manifest's `MLDSA65-Ed25519-SHA512:<base64 of 1,984 bytes>` entry. */
export async function generateCompositeKeyPair() {
  const [mlDsa, ed] = await Promise.all([crypto.subtle.generateKey('ML-DSA-65', true, ['sign', 'verify']), crypto.subtle.generateKey('Ed25519', true, ['sign', 'verify'])]);
  const [pqDer, edDer, pqPub, edPub] = (await Promise.all([
    crypto.subtle.exportKey('pkcs8', mlDsa.privateKey), crypto.subtle.exportKey('pkcs8', ed.privateKey),
    crypto.subtle.exportKey('raw-public', mlDsa.publicKey), crypto.subtle.exportKey('raw', ed.publicKey),
  ])).map((buf) => Buffer.from(buf));
  if (pqDer.length !== 54 || edDer.length !== 48 || pqPub.length !== ML_DSA_65_PUBLIC_KEY_BYTES || edPub.length !== ED25519_PUBLIC_KEY_BYTES) {
    throw new Error(`unexpected composite key lengths (${pqDer.length}, ${edDer.length}, ${pqPub.length}, ${edPub.length})`);
  }
  return { pem: `${toPkcs8Pem(pqDer)}${toPkcs8Pem(edDer)}`, publicKey: `${COMPOSITE_KEY_PREFIX}${Buffer.concat([pqPub, edPub]).toString('base64')}` };
}

function rawSpki(keyObject, prefix, expectedBytes, label) {
  const spki = keyObject.export({ type: 'spki', format: 'der' });
  if (spki.length !== prefix.length + expectedBytes || !spki.subarray(0, prefix.length).equals(prefix)) throw new Error(`unexpected ${label} SPKI encoding (${spki.length} bytes)`);
  return spki.subarray(prefix.length);
}

/** The bytes of `<id>.pem` for a key of `kind`. A composite key file is read no further than one byte past its 64 KiB
 * bound, and refused by size when it reaches it; an Ed25519 file is read whole, for OpenSSL's loader. */
export function readKeyFile(path, kind) {
  if (kind !== COMPOSITE_ALGORITHM) return readFileSync(path);
  const bytes = Buffer.alloc(MAX_COMPOSITE_KEY_FILE_BYTES + 1), fd = openSync(path, 'r');
  let length = 0;
  try {
    // Each pass reads at least one byte or ends, so this stops within the buffer.
    while (length < bytes.length) {
      const read = readSync(fd, bytes, length, bytes.length - length, null);
      if (read === 0) break;
      length += read;
    }
  } finally { closeSync(fd); }
  if (length > MAX_COMPOSITE_KEY_FILE_BYTES) refuse(`${path} is over ${MAX_COMPOSITE_KEY_FILE_BYTES} bytes; a ${COMPOSITE_ALGORITHM} key file must be at most ${MAX_COMPOSITE_KEY_FILE_BYTES}`);
  return bytes.subarray(0, length);
}

/** Parse `<id>.pem`: one Ed25519 private key (passed through OpenSSL's PEM parser so
 * non-UTF-8 `Bag Attributes`, trailing header spaces, and certificates of any size
 * keep loading), or two PKCS#8 blocks (ML-DSA-65 then Ed25519, bounded to 64 KiB). */
export function parseKeyFile(raw, path) {
  const privateBlocks = [], outsideLines = [];
  let open = null;
  // `latin1` maps every byte 1:1 without UTF-8 rejection on OpenSSL preambles.
  for (const line of raw.toString('latin1').split(/\r?\n/)) {
    if (!open) {
      const begin = PEM_BEGIN.exec(line);
      if (begin) open = { label: begin[1], lines: [line] };
      else outsideLines.push(line);
    } else if (PEM_BEGIN.test(line)) {
      refuse(`${path} is not a PEM private key: unexpected PEM boundary outside its PEM blocks`);
    } else {
      open.lines.push(line);
      if (PEM_END.exec(line)?.[1] === open.label) {
        privateBlocks.push({ label: open.label, text: `${open.lines.join('\n')}\n` });
        open = null;
      }
    }
  }
  // An unfinished block's lines are outside every block; a loop, because a spread of that many arguments can overflow.
  if (open) for (const line of open.lines) outsideLines.push(line);
  const parseBlock = (input) => { try { return createPrivateKey(input); } catch (e) { refuse(`${path} is not a PEM private key: ${e.message}`); } };
  if (privateBlocks.length <= 1) {
    if (outsideLines.some((line) => STRAY_PRIVATE_BOUNDARY.test(line))) refuse(`${path} is not a PEM private key: unexpected PEM boundary outside its PEM blocks`);
    const key = parseBlock(raw);
    if (key.asymmetricKeyType === 'ed25519') return { algorithm: ED25519_ALGORITHM, ed25519: key, ed25519Public: rawSpki(createPublicKey(key), ED25519_SPKI_PREFIX, ED25519_PUBLIC_KEY_BYTES, 'Ed25519') };
    if (key.asymmetricKeyType === 'ml-dsa-65') refuse(`${path} holds only an ML-DSA-65 private key (1 PEM block); ${COMPOSITE_FILE_RULE}`);
    refuse(`${path} is a ${key.asymmetricKeyType} key; the head is signed with Ed25519 or ${COMPOSITE_ALGORITHM}`);
  }
  if (raw.length > MAX_COMPOSITE_KEY_FILE_BYTES) refuse(`${path} is ${raw.length} bytes; a ${COMPOSITE_ALGORITHM} key file must be at most ${MAX_COMPOSITE_KEY_FILE_BYTES}`);
  if (outsideLines.some((line) => /[^ \t]/.test(line))) refuse(`${path} is not a PEM private key: unexpected content outside PEM blocks`);
  if (privateBlocks.length !== 2) refuse(`${path} holds ${privateBlocks.length} private key PEM blocks; expected 1 (Ed25519) or 2 (${COMPOSITE_ALGORITHM}: ML-DSA-65 then Ed25519)`);
  if (privateBlocks[0].label !== 'PRIVATE KEY' || privateBlocks[1].label !== 'PRIVATE KEY') refuse(`${path}: ${COMPOSITE_FILE_RULE}`);
  const [first, second] = privateBlocks.map((b) => parseBlock(b.text)), [t0, t1] = [first.asymmetricKeyType, second.asymmetricKeyType];
  if (t0 === 'ed25519' && t1 === 'ml-dsa-65') refuse(`${path} has its PKCS#8 blocks reversed (Ed25519 before ML-DSA-65); ${COMPOSITE_FILE_RULE}`);
  if (t0 !== 'ml-dsa-65' || t1 !== 'ed25519') refuse(`${path} holds ${t0} then ${t1}; ${COMPOSITE_FILE_RULE}`);
  return {
    algorithm: COMPOSITE_ALGORITHM, mlDsa65: first, ed25519: second,
    mlDsa65Public: rawSpki(createPublicKey(first), ML_DSA_65_SPKI_PREFIX, ML_DSA_65_PUBLIC_KEY_BYTES, 'ML-DSA-65'),
    ed25519Public: rawSpki(createPublicKey(second), ED25519_SPKI_PREFIX, ED25519_PUBLIC_KEY_BYTES, 'Ed25519'),
  };
}

export const hasCompositeKey = (keys) => Boolean(keys && typeof keys === 'object' && Object.values(keys).some((v) => typeof v === 'string' && v.startsWith(COMPOSITE_KEY_PREFIX)));
export const signerAlgorithm = (signer) => (signer?.algorithm === COMPOSITE_ALGORITHM || signer?.algorithm === ED25519_ALGORITHM ? signer.algorithm : typeof signer?.publicKey === 'string' && signer.publicKey.startsWith(COMPOSITE_KEY_PREFIX) ? COMPOSITE_ALGORITHM : ED25519_ALGORITHM);

export function assertSignerMatchesCohort(signer, cohortKeys, streamLabel) {
  if (!cohortKeys || typeof cohortKeys !== 'object' || Array.isArray(cohortKeys) || !Object.keys(cohortKeys).length) refuse(`${streamLabel}: compat.inputs carries no verification keys`);
  const cohortKind = hasCompositeKey(cohortKeys) ? COMPOSITE_ALGORITHM : ED25519_ALGORITHM, signerKind = signerAlgorithm(signer);
  if (cohortKind !== signerKind) refuse(`cannot sign ${streamLabel} with ${signerKind} key ${signer.keyId}: this cohort carries ${cohortKind} keys`);
  if (!Object.hasOwn(cohortKeys, signer.keyId) || (signer.publicKey !== undefined && cohortKeys[signer.keyId] !== signer.publicKey)) {
    refuse(`cannot sign ${streamLabel} with key ${signer.keyId}: signing key ${signer.keyId} is not carried by this cohort`);
  }
}

export const placeholderSignature = (signer) => (signerAlgorithm(signer) === COMPOSITE_ALGORITHM
  ? { keyId: signer.keyId, [COMPOSITE_ALGORITHM]: `${'A'.repeat(4498)}==` }
  : { keyId: signer.keyId, ed25519: `${'A'.repeat(86)}==` });
