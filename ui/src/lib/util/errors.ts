export interface FriendlyError {
  title: string;
  detail: string;
  hint: string;
}

/** Maps a backend error code to a specific, actionable explanation. */
export function friendlyError(code: string, message: string, target = 'the server'): FriendlyError {
  switch (code) {
    case 'dns':
      return {
        title: 'Host not found',
        detail: message,
        hint: 'Check the hostname for typos, and that your network and DNS are working.',
      };
    case 'connection_refused':
      return {
        title: 'Connection refused',
        detail: message,
        hint: `Nothing is accepting SSH connections at that address and port. Check the port number and that the SSH service is running and listening on ${target}.`,
      };
    case 'timeout':
      return {
        title: 'Connection timed out',
        detail: message,
        hint: 'The host did not answer. Check the address, your network, and any firewall or VPN in between.',
      };
    case 'auth_failed':
      return {
        title: 'Authentication failed',
        detail: message,
        hint: 'The server rejected the credentials. Check the username, password or key, and that the key is authorised on the server.',
      };
    case 'bad_key':
      return {
        title: 'Cannot use the private key',
        detail: message,
        hint: 'Check the identity file path and that it is a valid, unencrypted-or-passphrase-protected private key.',
      };
    case 'agent_unavailable':
      return {
        title: 'SSH agent unavailable',
        detail: message,
        hint: 'Start ssh-agent (or your desktop keyring agent) and add your key with ssh-add, then retry.',
      };
    case 'agent_empty':
      return {
        title: 'The SSH agent has no keys',
        detail: message,
        hint: 'Add a key with ssh-add, or switch this host to key or password authentication.',
      };
    case 'hostkey_rejected':
      return {
        title: 'Host key rejected',
        detail: 'You declined to trust this server’s key.',
        hint: 'Connect again and accept the fingerprint if you have verified it.',
      };
    case 'hostkey_changed':
      return {
        title: 'Host key changed: connection refused',
        detail: message,
        hint: 'The server presented a different identity than the one on record. Do not continue unless you know why it changed.',
      };
    case 'keyring':
      return {
        title: 'Keyring unavailable',
        detail: message,
        hint: 'Skiff stores passwords in the system keyring (Secret Service). Make sure gnome-keyring or KWallet is running and unlocked.',
      };
    default:
      return { title: 'Could not connect', detail: message, hint: 'See the message above for details.' };
  }
}
