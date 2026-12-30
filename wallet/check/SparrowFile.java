// Reads and writes a PSBT with drongo, the library inside Sparrow, the way
// Sparrow opens and saves files: inside the program it is version 2, on disk
// version 0.  Signatures in it are checked.  With a descriptor instead, it
// prints the wallet's first receiving address.
import com.sparrowwallet.drongo.*;
import com.sparrowwallet.drongo.psbt.PSBT;
import com.sparrowwallet.drongo.wallet.*;
import java.nio.file.*;

class SparrowFile {
    public static void main(String[] a) throws Exception {
        Network.set(Network.REGTEST);
        if(a[0].startsWith("wsh(")) {
            Wallet wallet = OutputDescriptor.getOutputDescriptor(a[0]).toWallet();
            WalletNode first = wallet.getNode(KeyPurpose.RECEIVE);
            first.fillToIndex(0);
            System.out.println(first.getChildren().iterator().next().getAddress());
            return;
        }
        byte[] in = Files.readAllBytes(Path.of(a[0]));
        PSBT psbt = PSBT.isPSBT(in) ? new PSBT(in, true) : PSBT.fromString(new String(in).trim(), true);
        psbt.convertVersion(2);
        Files.write(Path.of(a[1]), psbt.getForExport().serialize());
    }
}
