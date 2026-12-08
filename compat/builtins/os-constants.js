// node:os: the constants of the platform, and the shape of the facts of the user.
import os from "node:os";

const { constants } = os;
console.log(Object.keys(constants).join(), constants.UV_UDP_REUSEADDR);
console.log(JSON.stringify(constants.signals));
console.log(Object.getPrototypeOf(constants.signals) === null, Object.isFrozen(constants.signals));
console.log(JSON.stringify(constants.errno));
console.log(JSON.stringify(constants.priority), JSON.stringify(constants.dlopen));
const user = os.userInfo();
console.log(Object.getPrototypeOf(user), Object.keys(user).join(), user.homedir === process.env.HOME);
console.log(os.loadavg().length, Number.isInteger(os.uptime()), os.cpus().length === os.availableParallelism());
