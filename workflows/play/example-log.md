# Sub CA ceremony: witness's log

2027-01-01 02:48 UTC. **A rehearsal on emulated boxes with throwaway keys.**

## Before: the root exists

- [x] **Officer and operator:** set up the root box: SO-PIN, then user PIN, typed on it (5 s)
- [x] **Operator:** make the root key and certificate (2 s)
  - `root.pem` `02c679ae74a3e7f99a977fd1fe007f05d4a067647630a4feda0783b617ecf4c9`
  - `root.pub` `230f6929444609b4c5a2a4800e27affbf2829472fa13f24be14916b6be01fa2f`

## 1. Open

- [x] **Officer and operator:** set up the servers box (6 s)
- [x] **Officer and operator:** set up the people box (5 s)
- [x] **Officer and operator:** set up the spare box (5 s)
- [x] **Holders:** Alice, Bob and Carol each make a key for their share (0 s)
  - `alice.pub` `cdda1f2b3b81b7002ae272246d5875df6e617d9e442ef9112e8e322dd1ae16d7`
  - `bob.pub` `3ab3074b53a048874840835851538fdf3ca79ec4fb8d52a4d5aace9b19d58596`
  - `carol.pub` `550b019e88762daa10f02ed68e193c3801f357688e4ca18af51d0f337704aab6`

## 2. Make the sub CA keys, one box each

- [x] **Officer:** split the servers box's backup key 2 of 3 (3 s)
  - `share-alice.sealed` `d5fd19411543cb2003bf24e1c1c08cd3ba89cc123dabfd8806df04a5ccda2da6`
  - `share-bob.sealed` `fbcf145fe4777705f3df3640adce3767abbb82e8feccab2edd7656060a768974`
  - `share-carol.sealed` `e090e71227038b72794c6125c89c61646f5ec48facb1e59804e7ac0308741182`
- [x] **Operator:** make the servers CA key, back it up, sign the request (3 s)
  - `servers.csr` `2372a7b2be353004a709a3a45b634622c4bcea8c40fe45f7dee4b219fc3a3762`
  - `servers.pub` `6519f318cc7a88f7504e1ad3a555f38865e7340c8e193ed6bb5a9fe991caf149`
  - `servers.wrapped` `a4e83a0a76bcf784f553ea9894f1752f319010a4ae4ecbda07459321d408c511`
- [x] **Officer:** split the people box's backup key 2 of 3 (3 s)
  - `people-share-alice.sealed` `d45b5cd4899e18b68e85e94d05905a8f21ccf51de4cb9df7e9e7de9b6cfe2fb6`
  - `people-share-bob.sealed` `9cdabe999c2c52abaf02ae49b4fae58867061e1fcaac23f60fbf23e520cab25e`
  - `people-share-carol.sealed` `faa39a51fa29b385dc726ccb835ff65d5eb95496beefe30ce05acfc3473abda1`
- [x] **Operator:** make the people CA key, back it up, sign the request (3 s)
  - `people.csr` `efa69f84c98739a26ca6cd188d7be105243bf0277b4e93fe4393a0c51337a00f`
  - `people.pub` `9bec34177216253c396f28979a33ffc95a98d54210292f44fe97f5cd9f9aa738`
  - `people.wrapped` `fcdc01c2f37cbd39d531c9b5d7db6b80eb783b1fcb8bd7fc1971636de978e08f`
- [x] **Holders:** each checks that their share fits and names the backup (0 s)

## 3. The root signs them

- [x] **Witness:** a request changed on the way is noticed: other hash, and the root's tool refuses it (1 s)
- [x] **Operator:** root certifies the servers CA, for server certificates only (1 s)
  - `servers.pem` `b9f5254addeed707be5290c6ff1e43d4e190f8224b422b54327c070ecfb927c2`
- [x] **Operator:** root certifies the people CA, for client certificates only (1 s)
  - `people.pem` `b5a7e4ef257939cd04c1cb795cc36595170a296b469008b46c9165e495f336fd`
- [x] **Operator:** root publishes its first revocation list, empty (1 s)
  - `root-1.crl` `a8da0079da661f30fb09afbb37a34b996b6cfe36bdc09937cedd7367c68f22af`

## 4. Prove that issuing is split

- [x] **Operator:** the servers CA issues a server certificate (1 s)
  - `ana.csr` `25c6a7ade2e30387c8d9e72a3c50f84ff3b6d68ba496da0d02628be1afdc90f5`
  - `web.csr` `72bee13f7be4c8eaab569042e230a9f62118bd427f5e82cb7409ed932931705d`
  - `web.pem` `b2d08a62576ab1b6c1fe3036bebc50846da076f2f805e5cbe9e134b99628225e`
- [x] **Witness:** it refuses a personal certificate, and a CA below itself (2 s)
- [x] **Operator:** the people CA issues a personal certificate (1 s)
  - `ana.pem` `cea31c045ed1cac5ba3ff915f80ac08fff829548d8ab00d00070d2c2a109bcf0`
- [x] **Witness:** its box can't sign as the servers CA (1 s)

## 5. Prove the backup, on the spare box

- [x] **Holders:** one share is not enough (2 s)
  - `alice-1.sealed` `356549459ad37d77a68d4bb95267f75bdb7930b97453a50e96792d322e3af321`
  - `spare-1.pub` `8a7d7bb9078857113ac59ef1a08757a1471ebe15be4adbee5d33343b984352e4`
- [x] **Holders:** two of three shares open the backup (4 s)
  - `alice-2.sealed` `8331545c22bff7569d84f839f510ea786c2dd3187d2ce2bd1212ec0d8bdf81e4`
  - `carol-2.sealed` `49706571ba3176b7c7532909f348eecb72b91f9a830faa0b5e2452fb924d42f0`
  - `spare-2.pub` `f49f35fdc27862e1523b5b440199038cb0779badc64ccc987e6f1510761a1fc9`
- [x] **Operator:** the spare box signs as the servers CA (1 s)
  - `web-spare.pem` `bf38c971fdd07d29af31a2deb33ed33a9d37673924aa99d4789e65427412c315`
- [x] **Officer:** wipe the spare box: switch 5, then hold APPROVE for 10 seconds (11 s)

## 6. Drill: the people box is stolen

- [x] **Operator:** root revokes the people CA only (1 s)
  - `root-2.crl` `8130cd9f615dc3a1666714363821c41952ce8259cfcf91fe5e173510b25445cc`

## 7. ML-KEM: a secret for the box

- [x] **Operator:** make an ML-KEM-1024 key, and certify it under the servers CA (2 s)
  - `files.pem` `aaef1a0378c026f9e6120108dc096a6aa8fb20d1e17fa19c826137607a708ec5`
  - `files.pub` `4b0ab88fb81d7dbfae9afad17bf05a149c4a256386f83fbb1e98b2d1572ff8c2`
- [x] **Operator:** the sender and the box get the same 32-byte secret (1 s)
  - `files.ct` `b44f905d42fa9c5c8156970fda5fe58c38cf56448b1844ca5a0d9c5ff9ec32cb`

## 8. Close

- [x] **Witness:** no PIN was in anything that crossed the cable (0 s)

**PASS**, 69 s.
