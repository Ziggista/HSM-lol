# PQC chips you can buy from component distributors

Checked 30 December 2026 (Brisbane time). Prices are for one unit unless stated. Stock moves daily, so treat the counts as a snapshot.

## Short answer

- **RS Australia lists none of them.** Searching RS for the two best part numbers (MCXN947T and MEC1753B) returned only unrelated parts. RS does carry the older MCX N chips without the "T", which have no PQC.
- **Three chips with ML-DSA built in can be bought today**, from DigiKey, Mouser or element14: NXP MCX W72, NXP MCX N "T" and Microchip MEC1753B.
- **Only one of the three signs with ML-DSA for your own application today: the NXP MCX W72.** NXP's own example generates ML-DSA-65 and ML-DSA-87 keys and signs with them inside the chip's secure enclave. It costs about US$8 and comes in a 48-pin package with no balls underneath.
- **The chip the project was waiting for, SEALSQ's QVault TPM 185, still can't be bought** from any distributor.

So "there is still no chip support for ML-DSA" is no longer true, but none of these is a finished, certified secure element that you wire up and send standard commands to. Each one is a microcontroller that needs its own firmware.

## For the mate's question: ML-DSA sizes, where the key lives, can an individual buy it

| Chip | ML-DSA sizes | Does the private key stay inside? | Can an individual buy it now? |
|---|---|---|---|
| **NXP MCX W72** (MCXW727A/C/D) | 65 and 87 shown in NXP's example; ML-KEM-1024 too. 44 not shown, so unconfirmed. | The key is generated and used inside the secure enclave. The enclave has no storage of its own, so to keep a key across power-off it hands out a copy encrypted under a key unique to that one chip, and the main firmware stores that. | **Yes.** DigiKey, singles from US$8.11, about 700 to 1,900 in stock per variant. |
| **NXP MCX N "T"** (MCXN947T and relatives) | 87 only, and only in the boot ROM | The ROM checks ML-DSA-87 signatures on firmware and signs a device identity statement. It does not sign your data. NXP says run-time PQC comes with its December 2026 software release and was not available at launch. | **Yes.** Mouser Australia, A$26.07, 420 in stock (172-pin version). |
| **Microchip MEC1753B** | Not published. The datasheet is behind Microchip's sign-in. | Microchip says it generates ML-DSA keys and signs for attestation in fixed hardware. Whether your own firmware can use that for other signing is not public. | **Yes.** DigiKey, US$9.54, 260 in stock. |
| **SEALSQ QVault TPM 185** | 44, 65 and 87 | Yes, as a TPM | **No.** Part numbers are still "TBD". Samples go to partners through SEALSQ's contact form. |
| **Lattice MachXO5-NX TDQ** (FPGA) | Listed, sizes not checked | Yes | **Not really.** US$299, none in stock, next stock estimated October 2027. |

ML-DSA-87 is one of the three sizes in FIPS 204, so the mate is right about that.

## 1. NXP MCX W72: the one to look at

A Bluetooth and Thread microcontroller (Cortex-M33, 2 MB flash) with NXP's EdgeLock Secure Enclave, a separate protected processor inside the chip.

- **What it does:** NXP's software kit has an example, `ele_pqc`, that asks the enclave to generate a key pair, sign and verify with ML-DSA-65 and ML-DSA-87, and agree a secret with ML-KEM-1024. It has been in the kit since version 26.06 and needs the newest enclave firmware, which the kit supplies. [NXP example](https://mcuxpresso.nxp.com/mcuxsdk/latest/html/examples/secure-subsystem_examples/ele_pqc/readme.html)
- **Where the key lives:** inside the enclave while in use. For storage it is exported wrapped under a key unique to that chip and kept in the main flash. [MCX W72 security manual](https://www.nxp.com.cn/docs/en/reference-manual/MCXW72SRM.pdf)
- **Buying it:** [DigiKey's MCX W72 page](https://www.digikey.com/en/product-highlight/n/nxp-semi/mcx-w72-multiprotocol-wireless-mcus) shows MCXW727AMFTBR at US$8.11 (1,873 in stock), MCXW727DMFTBR at US$8.36 (1,891) and MCXW727CMFTBR at US$8.60 (716). NXP's own store sells them from US$4.28 but shows a minimum order of 1,300.
- **Package:** 48-pin HVQFN. JLCPCB can place it, and it can be reworked at home with hot air.
- **Development board:** FRDM-MCXW72, US$33.59 at NXP, shown as "pending stock". Distributor stock not checked.

What is not confirmed:

- **It is unproven here.** This comes from NXP's documents. Nobody on this project has run it.
- **The ML-DSA maths is probably enclave firmware, not dedicated circuitry.** The datasheet's list of hardware algorithms stops at RSA and elliptic curves. The key is still kept away from the main firmware, which is the part that matters for an HSM.
- **No certification covers the PQC functions**, as far as NXP's pages say.
- **USB.** It is a radio chip and I did not find USB on it. If it has none, it would sit beside the RP2354A as a signing chip, in the role planned for the TPM, and not replace it.
- **ML-DSA-44** is not in the example.

## 2. NXP MCX N "T" family: ML-DSA-87 in the boot ROM

MCX N24T, N52T, N53T, N54T, N55T and N94T. Same pins as the ordinary MCX N chips.

- **What it does:** the ROM accepts firmware only if it carries a valid ECDSA P-384 signature, or both P-384 and ML-DSA-87. Device attestation can also be P-384 plus ML-DSA-87. [Data sheet](https://www.nxp.jp/docs/en/data-sheet/MCXNTP184M170F70.pdf)
- **What it does not do yet:** sign application data. NXP's launch post on 1 December 2026 says run-time PQC is planned for software release 26.12 and "will not yet be available at launch". [NXP post](https://www.nxp.com/company/about-nxp/smarter-world-blog/BL-MCXN-POST-QUANTUM-SECURITY)
- **Buying it:**
  - [Mouser Australia](https://au.mouser.com/c/?q=MCXN947T): MCXN947TVPBT (172-pin) A$26.07, 420 in stock. MCXN947TVKLT (100-pin) A$22.58, 450 on order.
  - [element14 Australia](https://au.element14.com/search?st=MCXN947T): four MCXN947T packages at A$23.04 to A$23.70 before GST, all "available to order", none in stock.
  - Board FRDM-MCXN947T: A$38.05 at Mouser Australia (571 on order), A$36.42 before GST at element14 (to order), US$25 at NXP with 15 in stock.
- **Use for this project:** it would give quantum-safe secure boot, which the RP2350 can't. It is not a place to keep a CA key yet.

## 3. Microchip MEC1753B: PQC in fixed hardware, built for laptops

A laptop embedded controller (Cortex-M4F) with ML-DSA, ML-KEM and LMS checking "implemented in immutable hardware". [Microchip page](https://www.microchip.com/en-us/products/microcontrollers/embedded-controllers/notebook-desktop/mec175xb)

- **Buying it:** DigiKey has [MEC1753B-B0-I/SZ](https://www.digikey.com/en/products/detail/microchip-technology/MEC1753B-B0-I-SZ/29216932) (144-ball) at US$9.54 with 260 in stock, and [MEC1753B-B0-I/LJ](https://www.digikey.com/en/products/detail/microchip-technology/MEC1753B-B0-I-LJ/29216969) (176-ball) at US$9.72 with 168 in stock, both sold singly. Mouser Australia and Microchip's own store only sell full trays of 168 or 260.
- **Drawbacks:** ball-grid packages, so factory assembly only. The full datasheet needs a Microchip account. The evaluation board plugs into an Intel laptop reference platform. Which ML-DSA sizes it has, and whether your firmware can sign arbitrary data with a key that stays inside, are not public.

## 4. SEALSQ QVault TPM 185 and QS7001: rechecked, still not buyable

- The [QVault TPM 185 datasheet](https://www.sealsq.com/hubfs/Data%20Sheets/QVaultTPM_185_Datasheet.pdf?hsLang=en) still lists both the chip and its development kit as "TBD".
- SEALSQ's page said sampling was planned for November 2026. On 3 December 2026 it announced QS7001 evaluation kits and QVault engineering samples for partners, ordered through its contact form.
- DigiKey's SEALSQ range holds only the older VaultIC chips, which have no PQC.
- Steliau Technology in France lists both chips as "ask a quote".
- An outside analysis dated 3 December 2026 puts TPM 185 certification at May 2027. That figure is the analyst's reading, not SEALSQ's own page.

The enquiry already drafted in `product/sealsq-enquiry.md` is still the way in.

## 5. Chips that mention PQC but won't hold an ML-DSA key for you

| Chip | What the PQC is | Why it doesn't help |
|---|---|---|
| Infineon OPTIGA TPM SLB 9672 and 9673 | XMSS protects the TPM's own firmware updates | No ML-DSA or ML-KEM commands. Infineon says the fully PQC SLB 9678 is "coming in 2027". |
| ST ST33KTPM | LMS protects its own firmware updates | ST says ML-DSA and ML-KEM may come by later firmware. |
| Winbond W77Q secure flash | LMS for update signatures | Verification only, and documents need an NDA. |
| Infineon PSOC Control C3 Performance | LMS and XMSS in hardware; ML-DSA-44, 65, 87 through the wolfSSL library | ML-DSA is software, as on the RP2350. Samples only. |
| Microchip dsPIC33AK, Renesas RA, Nuvoton M2354 | Library support | Software on an ordinary microcontroller. |
| Infineon TEGRION SLC27, ST ST33K1M5, ST54M, Samsung S3SSE2A | Certified ML-DSA and ML-KEM | Sold to card and phone makers under agreement, not through distributors. |
| Microchip TS1800 and TS50x | ML-DSA, ML-KEM, LMS in hardware | Early-adopter programme only. |
| Lattice MachXO5-NX TDQ | ML-DSA, ML-KEM, LMS, XMSS block in an FPGA | US$299.42 at [DigiKey](https://www.digikey.com/en/products/detail/lattice-semiconductor-corporation/LFMXO5-55TDQ-8BBG400C/29161274), none in stock, 400-ball package. FPGA work is shelved anyway. |

## What this could mean for the HSM board

Not decided, only an option: an MCX W72 could take the place the board reserves for the QVault TPM 185, as the chip that holds the ML-DSA key, and it can be bought this week for about US$8. The cheap first step is one FRDM-MCXW72 board to run NXP's example and answer the open questions above before any board change.

## Not checked

- LCSC and Arrow stock for these parts.
- RS sites outside Australia.
- Shipping, GST and export paperwork. DigiKey lists the ordinary MCX N chips as export class 5A992C, the mass-market class.
