# Test certificates

Throwaway self-signed keys made only for the tests. Their password is `test-only`.
They protect nothing.

`issued.p12` is a signer under the test authority `ca.der`, and `token.der` is a time stamp
(RFC 3161) by a time server under it, on the bytes `a signature to be stamped`. All were made
with OpenSSL.
