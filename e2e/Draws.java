// SPDX-License-Identifier: Apache-2.0
// Draws from every random number generator Java offers, one round each millisecond, as a busy server would. A client
// that connects gets the last 20,000 rounds: the number of each round, the time of day, and what was drawn.
import java.io.*;
import java.net.*;
import java.security.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.random.*;

public class Draws {
    static String hex(byte[] it) { return HexFormat.of().formatHex(it); }
    static String some(SecureRandom from) { byte[] it = new byte[16]; from.nextBytes(it); return hex(it); }
    public static void main(String[] args) throws Exception {
        var secure = new SecureRandom();
        var sha1 = SecureRandom.getInstance("SHA1PRNG"); sha1.nextInt();
        var drbg = SecureRandom.getInstance("DRBG"); drbg.nextInt();
        var plain = new Random();
        var modern = RandomGenerator.getDefault();
        var said = new ArrayDeque<String>();
        var server = new ServerSocket(7001, 50, InetAddress.getLoopbackAddress());
        Thread.ofPlatform().daemon().start(() -> {
            while (true) try (var caller = server.accept(); var out = new PrintStream(new BufferedOutputStream(caller.getOutputStream()))) {
                synchronized (said) { said.forEach(out::println); }
            } catch (IOException gone) { }
        });
        System.out.println(System.getProperty("java.vm.version") + ", SecureRandom is " + secure.getAlgorithm());
        for (long round = 0; ; round++) {
            var line = round + " " + System.currentTimeMillis() + " " + some(secure) + " " + UUID.randomUUID() + " " + some(sha1) + " " + some(drbg)
                + " " + plain.nextLong() + " " + ThreadLocalRandom.current().nextLong() + " " + Math.random() + " " + modern.nextLong();
            synchronized (said) { said.add(line); if (said.size() > 20000) said.remove(); }
            Thread.sleep(1);
        }
    }
}
