const forge = require("node-forge");

// Exponent 1 isolates DigestInfo parsing without needing an attacker's private key.
const publicKey = forge.pki.rsa.setPublicKey(
  new forge.jsbn.BigInteger("f".repeat(256), 16),
  new forge.jsbn.BigInteger("1", 10),
);
const digest = forge.md.sha256.create().update("nested-digest-algorithm").digest().getBytes();

function signature(prefix) {
  const digestInfo = forge.util.hexToBytes(prefix) + digest;
  return (
    forge.util.hexToBytes("0001" + "ff".repeat(128 - digestInfo.length - 3) + "00") + digestInfo
  );
}

test("RSA verification rejects extra nested DigestAlgorithm elements", () => {
  const malformed = signature("30343010060960864801650304020105000401000420");
  expect(() => publicKey.verify(digest, malformed)).toThrow(/DigestInfo/);
});

test.each(["3031300d060960864801650304020105000420", "302f300b06096086480165030402010420"])(
  "RSA verification accepts valid DigestInfo with optional NULL: %s",
  (prefix) => {
    expect(publicKey.verify(digest, signature(prefix))).toBe(true);
  },
);

test("RSA verification still rejects a signature for a different message", () => {
  const valid = signature("3031300d060960864801650304020105000420");
  const otherDigest = forge.md.sha256.create().update("different message").digest().getBytes();
  expect(publicKey.verify(otherDigest, valid)).toBe(false);
});
